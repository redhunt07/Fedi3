/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/ui/screens/chat_thread_screen.dart';
import 'package:fedi3/ui/screens/media_viewer_screen.dart';
import 'package:fedi3/ui/screens/verify_contact_screen.dart';
import 'package:fedi3/ui/widgets/inline_media_tile.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

const _bob = 'https://fedi3.test/users/bob';

Map<String, dynamic> _key({
  bool verified = false,
  bool wasVerified = false,
  bool changed = false,
}) =>
    {
      'actor': _bob,
      'fingerprint': 'fp-1',
      'safety_number': '1234506789' * 6,
      'verified': verified,
      'was_verified': wasVerified,
      'changed': changed,
    };

FakeHttpClient _client(Map<String, dynamic> key) {
  final client = FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
  client.json('GET', '/_fedi3/chat/contact_keys', {
    'items': [key],
  });
  client.json('GET', '/_fedi3/chat/thread/members', {
    'items': [
      {'actor_id': 'https://example.test/users/alice', 'role': 'member'},
      {'actor_id': _bob, 'role': 'member'},
    ],
  });
  client.json('GET', '/_fedi3/chat/threads/t1', {
    'items': [
      {
        'message_id': 'm1',
        'thread_id': 't1',
        'sender_actor': _bob,
        'sender_device': 'dev',
        'created_at_ms': 1000,
        'edited_at_ms': null,
        'deleted': false,
        'body_json': jsonEncode({
          'op': 'message',
          'text': 'ciao',
          'attachments': [
            {
              'id': 'a',
              'url': 'https://relay.test/users/bob/media/a.bin#fedi3-e2e=1.k',
              'mediaType': 'image/png',
              'name': 'foto.png',
            },
          ],
        }),
      },
    ],
    'next': null,
  });
  client.json('POST', '/_fedi3/chat/status', {'statuses': <String, dynamic>{}});
  client.json('POST', '/_fedi3/chat/reactions', {'items': <dynamic>[]});
  client.route(
    'GET',
    '/_fedi3/stream',
    FakeHttpResponse(
        headers: const {'content-type': 'text/event-stream'}, body: ''),
  );
  return client;
}

Future<AppState> _app(FakeHttpClient client) async {
  CoreHttp.useTestClient(client);
  addTearDown(CoreHttp.reset);
  final app =
      buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
  await app.startCore();
  return app;
}

Future<void> _openThread(WidgetTester tester, FakeHttpClient client) async {
  await setUpPumpEnv(tester);
  final app = await _app(client);
  await pumpScreen(
      tester, ChatThreadScreen(appState: app, threadId: 't1', title: 'Bob'));
  await tester.pumpAndSettle();
}

Map<String, dynamic> _posted(FakeHttpClient client) {
  final index = client.requests.lastIndexWhere((http.BaseRequest r) =>
      r.method == 'POST' && r.url.path == '/_fedi3/chat/contact_keys');
  expect(index, isNonNegative);
  return jsonDecode(client.requestBodies[index]) as Map<String, dynamic>;
}

void main() {
  testWidgets('an encrypted photo is shown and opened from the local core only',
      (tester) async {
    await _openThread(tester, _client(_key()));
    final tile = tester.widget<InlineMediaTile>(find.byType(InlineMediaTile));
    expect(tile.url, startsWith('http://127.0.0.1:8788/_fedi3/chat/media/'));

    await tester.tap(find.byType(InlineMediaTile));
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    final viewer =
        tester.widget<MediaViewerScreen>(find.byType(MediaViewerScreen));
    expect(viewer.url, tile.url);
    expect(viewer.initialIndex, 0);
    // The address holds the key: no way to copy it or send it to a browser.
    expect(find.byIcon(Icons.content_copy), findsNothing);
    expect(find.byIcon(Icons.share), findsNothing);
    expect(find.byIcon(Icons.open_in_new), findsNothing);
  });

  testWidgets('nothing is shown while the key is the usual one',
      (tester) async {
    await _openThread(tester, _client(_key()));
    expect(find.textContaining('changed'), findsNothing);
    expect(find.textContaining('Verified'), findsNothing);
  });

  testWidgets('a verified contact is marked in the header', (tester) async {
    await _openThread(tester, _client(_key(verified: true)));
    expect(find.text('End-to-end encrypted · Verified'), findsOneWidget);
  });

  testWidgets('a changed key can be dismissed when it was never verified',
      (tester) async {
    final client = _client(_key(changed: true));
    await _openThread(tester, client);
    expect(find.textContaining('security key of bob changed'), findsOneWidget);
    client.json('GET', '/_fedi3/chat/contact_keys', {
      'items': [_key()],
    });
    await tester.tap(find.text('Got it'));
    await tester.pumpAndSettle();
    expect(_posted(client),
        {'actor': _bob, 'fingerprint': 'fp-1', 'action': 'accept'});
    expect(find.textContaining('changed'), findsNothing);
  });

  testWidgets('a verified contact with a new key needs an explicit choice',
      (tester) async {
    tester.view.physicalSize = const Size(800, 1600);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = _client(_key(changed: true, wasVerified: true));
    await _openThread(tester, client);
    expect(find.textContaining('Your messages wait'), findsOneWidget);
    expect(find.text('Got it'), findsNothing);

    await tester.tap(find.text('Verify'));
    await tester.pumpAndSettle();
    expect(find.byType(VerifyContactScreen), findsOneWidget);
    expect(find.text('12345'), findsNWidgets(6));

    await tester.tap(find.text('Accept without verifying'));
    await tester.pumpAndSettle();
    expect(client.requestsFor('POST', '/_fedi3/chat/contact_keys'), isEmpty);
    await tester
        .tap(find.widgetWithText(FilledButton, 'Accept without verifying'));
    await tester.pumpAndSettle();
    expect(_posted(client)['action'], 'accept');
  });

  testWidgets('marking and removing a verification', (tester) async {
    await setUpPumpEnv(tester);
    tester.view.physicalSize = const Size(800, 1600);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = _client(_key());
    final app = await _app(client);
    await pumpScreen(
        tester, VerifyContactScreen(appState: app, actor: _bob, name: 'Bob'));
    await tester.pumpAndSettle();
    client.json('GET', '/_fedi3/chat/contact_keys', {
      'items': [_key(verified: true)],
    });
    await tester.tap(find.text('Mark as verified'));
    await tester.pumpAndSettle();
    expect(_posted(client)['action'], 'verify');
    expect(find.text('Bob is verified.'), findsOneWidget);
    await tester.tap(find.text('Remove verification'));
    await tester.pumpAndSettle();
    expect(_posted(client)['action'], 'unverify');
  });

  testWidgets('a contact without a known key explains what to do',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = _client(_key());
    client.json('GET', '/_fedi3/chat/contact_keys', {'items': <dynamic>[]});
    final app = await _app(client);
    await pumpScreen(
        tester, VerifyContactScreen(appState: app, actor: _bob, name: 'Bob'));
    await tester.pumpAndSettle();
    expect(find.textContaining('not available now'), findsOneWidget);
    expect(find.text('Mark as verified'), findsNothing);
  });
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/services/relay_admin_api.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/state/config_store.dart';
import 'package:fedi3/state/moderation_store.dart';
import 'package:fedi3/ui/screens/chat_thread_screen.dart';
import 'package:fedi3/ui/screens/moderation_settings_screen.dart';
import 'package:fedi3/ui/screens/profile_screen.dart';
import 'package:fedi3/ui/widgets/relay_moderation_tabs.dart';
import 'package:fedi3/ui/widgets/timeline_activity_card.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

const bob = 'https://other.test/users/bob';

Map<String, dynamic> _post() => {
      'type': 'Create',
      'id': 'https://other.test/activities/1',
      'actor': bob,
      'object': {
        'id': 'https://other.test/notes/1',
        'type': 'Note',
        'attributedTo': bob,
        'content': '<p>hello</p>',
        'published': '2026-10-31T10:00:00Z',
      },
    };

FakeHttpClient _client({List<String> blocked = const []}) =>
    FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'))
      ..json('GET', '/_fedi3/blocks', {
        'actors': blocked,
        'domains': ['spam.example']
      })
      ..json('GET', '/_fedi3/mutes', {'actors': <String>[]})
      ..json('GET', '/users/bob', {
        'type': 'Person',
        'id': bob,
        'preferredUsername': 'bob',
        'name': 'Bob Rossi',
      });

Future<AppState> _app(FakeHttpClient client) async {
  CoreHttp.useTestClient(client);
  addTearDown(CoreHttp.reset);
  addTearDown(ModerationStore.instance.clear);
  final app =
      buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
  await app.startCore();
  return app;
}

Object? _sent(FakeHttpClient client, String path) {
  final index = client.requests
      .lastIndexWhere((r) => r.method == 'POST' && r.url.path == path);
  return index < 0 ? null : jsonDecode(client.requestBodies[index]);
}

Future<void> _settle(WidgetTester tester) async {
  for (var i = 0; i < 6; i++) {
    await tester.pump(const Duration(milliseconds: 100));
  }
}

void main() {
  testWidgets('blocking from a post asks first and hides the post at once',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = _client();
    final app = await _app(client);
    await pumpScreen(
      tester,
      Scaffold(
        body: ListView(
            children: [TimelineActivityCard(appState: app, activity: _post())]),
      ),
    );
    await _settle(tester);
    await tester.tap(find.byIcon(Icons.more_horiz_rounded));
    await _settle(tester);
    await tester.tap(find.textContaining('Block @bob'));
    await _settle(tester);
    expect(find.byType(AlertDialog), findsOneWidget);
    expect(_sent(client, '/_fedi3/blocks'), isNull);

    await tester.tap(find.widgetWithText(FilledButton, 'Block'));
    await _settle(tester);
    expect(_sent(client, '/_fedi3/blocks'), {'actor': bob, 'blocked': true});
    expect(find.byIcon(Icons.more_horiz_rounded), findsNothing);
  });

  testWidgets('a mute can be undone from the message', (tester) async {
    await setUpPumpEnv(tester);
    final client = _client();
    final app = await _app(client);
    await pumpScreen(
      tester,
      Scaffold(
        body: ListView(
            children: [TimelineActivityCard(appState: app, activity: _post())]),
      ),
    );
    await _settle(tester);
    await tester.tap(find.byIcon(Icons.more_horiz_rounded));
    await _settle(tester);
    await tester.tap(find.textContaining('Mute @bob'));
    await _settle(tester);
    expect(find.byIcon(Icons.more_horiz_rounded), findsNothing);
    await tester.tap(find.text('Undo'));
    await _settle(tester);
    expect(_sent(client, '/_fedi3/mutes'), {'actor': bob, 'muted': false});
    expect(find.byIcon(Icons.more_horiz_rounded), findsOneWidget);
  });

  testWidgets('a report needs a reason and names the post', (tester) async {
    await setUpPumpEnv(tester);
    tester.view.physicalSize = const Size(900, 1600);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = _client();
    final app = await _app(client);
    await pumpScreen(
      tester,
      Scaffold(
        body: ListView(
            children: [TimelineActivityCard(appState: app, activity: _post())]),
      ),
    );
    await _settle(tester);
    await tester.tap(find.byIcon(Icons.more_horiz_rounded));
    await _settle(tester);
    await tester.tap(find.text('Report'));
    await _settle(tester);
    final send = find.widgetWithText(FilledButton, 'Send report');
    expect(tester.widget<FilledButton>(send).onPressed, isNull);
    await tester.tap(find.text('Spam or scam'));
    await _settle(tester);
    await tester.tap(send);
    await _settle(tester);
    expect(_sent(client, '/_fedi3/report'), {
      'actor': bob,
      'objects': ['https://other.test/notes/1'],
      'comment': 'Spam or scam',
    });
    expect(find.text('Report sent. Thank you.'), findsOneWidget);
  });

  testWidgets('the profile of a blocked account offers to unblock it',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = _client(blocked: [bob]);
    final app = await _app(client);
    await pumpScreen(tester, ProfileScreen(appState: app, actorUrl: bob));
    await _settle(tester);
    expect(find.text('You blocked this account.'), findsOneWidget);
    expect(find.text('Follow'), findsNothing);
    await tester.tap(find.widgetWithText(OutlinedButton, 'Unblock'));
    await _settle(tester);
    expect(_sent(client, '/_fedi3/blocks'), {'actor': bob, 'blocked': false});
    expect(find.text('You blocked this account.'), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a chat with a blocked account has no composer', (tester) async {
    await setUpPumpEnv(tester);
    final client = _client(blocked: [bob])
      ..json('GET', '/_fedi3/chat/thread/members', {
        'items': [
          {'actor_id': bob, 'role': 'member'}
        ]
      });
    final app = await _app(client);
    await pumpScreen(tester,
        ChatThreadScreen(appState: app, threadId: 't1', title: 'Thread'));
    await _settle(tester);
    expect(find.byType(TextField), findsNothing);
    await tester.tap(find.text('Unblock'));
    await _settle(tester);
    expect(find.byType(TextField), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('the moderation page lists, unblocks and adopts old lists',
      (tester) async {
    await setUpPumpEnv(tester);
    // The page is a lazy list: tall enough to build its last group.
    tester.view.physicalSize = const Size(900, 1800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = _client(blocked: [bob]);
    final app = await _app(client);
    await app.replaceConfig(app.config!.copyWith(
        blockedDomains: ['old.example'], identityPrivateKeyPem: 'key'));
    await pumpScreen(tester, ModerationSettingsScreen(appState: app));
    await _settle(tester);
    expect(_sent(client, '/_fedi3/blocks'),
        {'domain': 'old.example', 'blocked': true});
    expect(app.config!.blockedDomains, isEmpty);
    expect(app.config!.identityPrivateKeyPem, 'key');
    expect(ConfigStore.load().data!['blockedDomains'], isEmpty);

    expect(find.text('Bob Rossi'), findsOneWidget);
    expect(find.text('spam.example'), findsOneWidget);
    await tester.tap(find.text('Unblock').first);
    await _settle(tester);
    expect(_sent(client, '/_fedi3/blocks'), {'actor': bob, 'blocked': false});
    expect(find.text('Bob Rossi'), findsNothing);
  });

  testWidgets('an administrator blocks a reported account', (tester) async {
    await setUpPumpEnv(tester);
    final client = _client()
      ..json('GET', '/admin/reports', {
        'reports': [
          {
            'id': 'r1',
            'created_at_ms': 0,
            'reporter': 'alice',
            'target': bob,
            'objects': <String>[],
            'comment': 'Spam or scam',
          }
        ]
      });
    await _app(client);
    await pumpScreen(
      tester,
      Scaffold(
        body: RelayReportsTab(
          api: RelayAdminApi(
              relayWs: 'wss://relay.example.test', adminToken: 'token'),
          onOpenProfile: (_) {},
        ),
      ),
    );
    await _settle(tester);
    expect(find.text('Spam or scam'), findsOneWidget);
    await tester.tap(find.text('Block on this relay'));
    await _settle(tester);
    expect(_sent(client, '/admin/blocks'),
        {'kind': 'actor', 'value': bob, 'reason': 'Spam or scam'});
    expect(
        client.requestsFor('POST', '/admin/reports/r1/resolve'), hasLength(1));
  });
}

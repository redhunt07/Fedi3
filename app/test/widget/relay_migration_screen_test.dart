/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/ui/screens/relay_migration_screen.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

/// A directory with the current relay, an open one, an invite-only one, one
/// where the name is taken and one that is down.
FakeHttpClient _client() {
  final client = FakeHttpClient();
  client.handler = (http.BaseRequest request) {
    final host = request.url.host;
    final path = request.url.path;
    FakeHttpResponse json(Object body) =>
        FakeHttpResponse(body: jsonEncode(body));
    if (path == '/_fedi3/migration/status') {
      return json({'followers_count': 7});
    }
    if (path == '/_fedi3/relay/directory' || path.endsWith('relays.json')) {
      return json({
        'schema': 'fedi3-relay-directory/v1',
        'updated_at': '2099-01-01T00:00:00Z',
        'relays': [
          for (final h in const [
            'example.test',
            'open.example',
            'club.example',
            'taken.example',
            'down.example',
          ])
            {
              'url': 'https://$h',
              'ws': 'wss://$h',
              'name': h,
              'operator': 'Test',
              'contact': 'https://$h',
              'added': '2026-11-07',
            },
        ],
      });
    }
    if (path == '/_fedi3/relay/me') {
      return json({'known': false, 'enabled': false, 'token_ok': false});
    }
    if (path == '/register') {
      // The invite-only relay takes no name it was not given by its operator.
      return FakeHttpResponse(
          statusCode: host == 'club.example' ? 401 : 201, body: 'created');
    }
    if (path == '/healthz') {
      return FakeHttpResponse(
          statusCode: host == 'down.example' ? 503 : 200, body: 'ok');
    }
    if (path == '/nodeinfo/2.0') {
      return json({'openRegistrations': host != 'club.example'});
    }
    if (path == '/.well-known/webfinger' && host == 'taken.example') {
      return json({'subject': 'acct:alice@taken.example'});
    }
    return FakeHttpResponse(statusCode: 404);
  };
  return client;
}

Future<FakeCoreRuntime> _pump(WidgetTester tester) async {
  await setUpPumpEnv(tester);
  CoreHttp.useTestClient(_client());
  addTearDown(CoreHttp.reset);
  final core = FakeCoreRuntime();
  final app = buildTestAppState(config: buildTestConfig(), core: core);
  await app.startCore();
  await pumpScreen(tester, RelayMigrationScreen(appState: app));
  await settleWithIo(tester);
  return core;
}

FilledButton _moveButton(WidgetTester tester) =>
    tester.widget<FilledButton>(find.ancestor(
        of: find.text('Move account'),
        matching: find.bySubtype<FilledButton>()));

Future<void> _choose(WidgetTester tester, String host) async {
  await tester.ensureVisible(find.text(host));
  await tester.tap(find.text(host));
  await settleWithIo(tester);
}

void main() {
  testWidgets('lists the other relays and waits for a choice', (tester) async {
    await _pump(tester);

    // The relay the account lives on is not offered as a destination.
    expect(find.text('example.test'), findsNothing);
    expect(find.text('open.example'), findsOneWidget);
    expect(find.text('Another relay…'), findsOneWidget);
    expect(find.text('Your 7 followers move with you, automatically.'),
        findsOneWidget);
    expect(_moveButton(tester).onPressed, isNull);
  });

  testWidgets('an open relay is checked on tap and the move is applied',
      (tester) async {
    final core = await _pump(tester);
    await _choose(tester, 'open.example');

    expect(find.text('This relay is ready for you. You can move.'),
        findsOneWidget);
    expect(
        find.text('Your address becomes @alice@open.example.'), findsOneWidget);
    expect(_moveButton(tester).onPressed, isNotNull);

    await tester.tap(find.text('Move account'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Move'));
    await settleWithIo(tester);

    final started = jsonDecode(core.lastConfigJson!) as Map<String, dynamic>;
    expect(started['public_base_url'], 'https://open.example');
    expect(started['relay_ws'], 'wss://open.example');
    expect(started['domain'], 'open.example');
    // The old relay is kept so the core runs the move instead of a switch.
    expect(started['previous_public_base_url'], 'https://example.test');
    expect(started['previous_relay_token'], 'relay-token-0123456789abcdef');
    expect((started['relay_token'] as String).length, greaterThanOrEqualTo(16));
    expect(started['relay_token'], isNot('relay-token-0123456789abcdef'));
  });

  testWidgets('an invite-only relay asks for the token of its operator',
      (tester) async {
    await _pump(tester);
    await _choose(tester, 'club.example');

    expect(find.textContaining('invite-only'), findsOneWidget);
    expect(_moveButton(tester).onPressed, isNull);

    await tester.enterText(
        find.widgetWithText(TextField, 'Token from the relay operator'),
        'operator-token-0123456789');
    await tester.pump();
    expect(_moveButton(tester).onPressed, isNotNull);
  });

  testWidgets('a taken name or a relay that is down blocks the move',
      (tester) async {
    await _pump(tester);

    await _choose(tester, 'taken.example');
    expect(find.textContaining('already taken'), findsOneWidget);
    expect(_moveButton(tester).onPressed, isNull);

    await _choose(tester, 'down.example');
    expect(find.textContaining('does not answer'), findsOneWidget);
    expect(_moveButton(tester).onPressed, isNull);
  });

  testWidgets('another relay is typed by hand, without the https part',
      (tester) async {
    await _pump(tester);
    await _choose(tester, 'Another relay…');

    await tester.enterText(
        find.widgetWithText(TextField, 'Relay address'), 'open.example');
    await tester.tap(find.text('Check'));
    await settleWithIo(tester);

    expect(find.text('This relay is ready for you. You can move.'),
        findsOneWidget);
    expect(_moveButton(tester).onPressed, isNotNull);
  });

  testWidgets('a relay that refuses the account changes nothing',
      (tester) async {
    final core = await _pump(tester);
    final starts = core.startCalls;
    await _choose(tester, 'club.example');
    await tester.enterText(
        find.widgetWithText(TextField, 'Token from the relay operator'),
        'a-token-nobody-issued-0123');
    await tester.pump();

    await tester.tap(find.text('Move account'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Move'));
    await settleWithIo(tester);

    expect(find.textContaining('did not accept your account'), findsOneWidget);
    expect(core.startCalls, starts);
    final running = jsonDecode(core.lastConfigJson!) as Map<String, dynamic>;
    expect(running['public_base_url'], 'https://example.test');
  });
}

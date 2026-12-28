/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/invite_link.dart';
import 'package:fedi3/services/invite_inbox.dart';
import 'package:fedi3/ui/app_root.dart';
import 'package:fedi3/ui/screens/first_run_screen.dart';
import 'package:fedi3/ui/screens/invite_input_screen.dart';
import 'package:fedi3/ui/screens/invite_screen.dart';
import 'package:fedi3/ui/screens/onboarding_screen.dart';
import 'package:fedi3/ui/screens/starter_packs_screen.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

const _link = 'https://relay.example/invite/bob';

void _useClient(FakeHttpClient client) {
  CoreHttp.useTestClient(client);
  addTearDown(CoreHttp.reset);
  addTearDown(InviteInbox.instance.take);
}

void main() {
  testWidgets('a pasted invitation is shown and can be dismissed',
      (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.linux;
    await setUpPumpEnv(tester);
    _useClient(FakeHttpClient());
    await pumpScreen(
        tester, FirstRunScreen(appState: buildTestAppState(config: null)));
    await tester.pumpAndSettle();

    await tester.ensureVisible(find.text('I have an invitation'));
    await tester.tap(find.text('I have an invitation'));
    await tester.pumpAndSettle();
    await tester.enterText(
        find.descendant(
            of: find.byType(InviteInputScreen),
            matching: find.byType(TextField)),
        'nonsense');
    await tester.tap(find.text('Continue'));
    await tester.pumpAndSettle();
    expect(find.text('This is not a Fedi3 invitation.'), findsOneWidget);

    await tester.enterText(find.byType(TextField), _link);
    await tester.tap(find.text('Continue'));
    await tester.pumpAndSettle();
    expect(find.text('@bob@relay.example invited you'), findsOneWidget);
    expect(find.text('I have an invitation'), findsNothing);

    await tester.tap(find.byIcon(Icons.close_rounded));
    await tester.pumpAndSettle();
    expect(InviteInbox.instance.value, isNull);
    debugDefaultTargetPlatformOverride = null;
  });

  testWidgets('an invited account uses that relay and finds who invited it',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient(defaultResponse: FakeHttpResponse());
    client.json('GET', '/_fedi3/identity/export', {
      'private_key_pem': 'fixture-key',
      'chat_identity_secret_b64': 'fixture-chat-secret',
    });
    _useClient(client);
    InviteInbox.instance.offer(_link);
    final app = buildTestAppState(config: null, core: FakeCoreRuntime());
    await pumpScreen(
      tester,
      OnboardingScreen(
          appState: app, initialRelay: InviteInbox.instance.value!.relay),
    );
    await settleWithIo(tester);
    await tester.enterText(find.widgetWithText(TextField, 'Username'), 'Carol');
    await tester.scrollUntilVisible(find.text('Save & open app'), 200,
        scrollable: find.byType(Scrollable).first);
    await tester.tap(find.text('Save & open app'));
    await settleWithIo(tester);
    expect(app.config!.publicBaseUrl, 'https://relay.example');
    expect(app.config!.username, 'carol');

    await tester.tap(find.text('OK'));
    await settleWithIo(tester);
    expect(find.byType(StarterPacksScreen), findsOneWidget);
    expect(find.text('@bob@relay.example'), findsOneWidget);
    expect(find.text('Follow 1'), findsOneWidget);
    expect(InviteInbox.instance.value, isNull);
  });

  testWidgets('a closed relay is reported before the account is created',
      (tester) async {
    await setUpPumpEnv(tester);
    _useClient(FakeHttpClient()
      ..json('GET', '/nodeinfo/2.0', {'openRegistrations': false}));
    final app = buildTestAppState(config: null);
    await pumpScreen(
      tester,
      OnboardingScreen(
          appState: app, initialRelay: InviteLink.tryParse(_link)!.relay),
    );
    await settleWithIo(tester);
    await tester.enterText(find.widgetWithText(TextField, 'Username'), 'carol');
    await tester.scrollUntilVisible(find.text('Save & open app'), 200,
        scrollable: find.byType(Scrollable).first);
    await tester.tap(find.text('Save & open app'));
    await settleWithIo(tester);
    // The form now asks for the code the operator of the relay gave out.
    await tester.scrollUntilVisible(
        find.byKey(const Key('onboardingInviteCode')), -200,
        scrollable: find.byType(Scrollable).first);
    await tester.scrollUntilVisible(find.textContaining('invite-only'), 200,
        scrollable: find.byType(Scrollable).first);
    expect(app.config, isNull);
  });

  testWidgets('only the chosen accounts are followed and failures stay',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient()
      ..json('GET', '/_fedi3/relay/peers', {
        'items': [
          {'username': 'dave', 'actor_url': 'https://example.test/users/dave'},
        ]
      })
      ..json('POST', '/_fedi3/social/follow', {});
    _useClient(client);
    await pumpScreen(
      tester,
      StarterPacksScreen(
        appState: buildTestAppState(config: buildTestConfig()),
        inviter: InviteLink.tryParse(_link),
      ),
    );
    await settleWithIo(tester);
    // WebFinger answers 404 for dave: the inviter needs no lookup.
    await tester.tap(find.text('@dave@example.test'));
    await settleWithIo(tester);
    await tester.tap(find.text('Follow 2'));
    await settleWithIo(tester);
    expect(client.requestsFor('POST', '/_fedi3/social/follow'), hasLength(1));
    expect(client.requestBodies.join(),
        contains('https://relay.example/users/bob'));
    expect(find.text('Not reachable right now: @dave@example.test'),
        findsOneWidget);
    expect(find.text('Follow 1'), findsOneWidget);
  });

  testWidgets('the invitation shows its code and warns about an old relay',
      (tester) async {
    await setUpPumpEnv(tester);
    _useClient(FakeHttpClient());
    await pumpScreen(tester,
        InviteScreen(appState: buildTestAppState(config: buildTestConfig())));
    await settleWithIo(tester);
    expect(find.byType(QrImageView), findsOneWidget);
    expect(find.text('https://example.test/invite/alice'), findsOneWidget);
    expect(find.textContaining('must be updated'), findsOneWidget);
  });

  testWidgets('a link opened from outside reaches the first-run screen',
      (tester) async {
    await setUpPumpEnv(tester);
    _useClient(FakeHttpClient());
    await tester.pumpWidget(AppRoot(appState: buildTestAppState(config: null)));
    await settleWithIo(tester);
    await tester.binding.defaultBinaryMessenger.handlePlatformMessage(
      'flutter/navigation',
      const JSONMethodCodec().encodeMethodCall(const MethodCall(
        'pushRouteInformation',
        {'location': 'fedi3://invite?relay=https://relay.example&user=bob'},
      )),
      (_) {},
    );
    await settleWithIo(tester);
    expect(tester.takeException(), isNull);
    expect(find.text('@bob@relay.example invited you'), findsOneWidget);
  });
}

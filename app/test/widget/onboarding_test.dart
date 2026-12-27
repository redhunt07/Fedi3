/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/services/identity_sync.dart';
import 'package:fedi3/ui/screens/onboarding_screen.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

void main() {
  testWidgets(
    'AW-02 onboarding rejects an empty username with an inline error',
    (tester) async {
      await setUpPumpEnv(tester);
      CoreHttp.useTestClient(
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}')),
      );
      addTearDown(CoreHttp.reset);
      final app = buildTestAppState(config: null);
      await pumpScreen(
        tester,
        OnboardingScreen(appState: app, mode: OnboardingMode.createNew),
      );
      await settleWithIo(tester);

      final usernameField = find.widgetWithText(TextField, 'Username');
      expect(usernameField, findsOneWidget);
      await tester.enterText(usernameField, '');
      await tester.pump();

      await tester.scrollUntilVisible(
        find.text('Save & open app'),
        200,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.tap(find.text('Save & open app'));
      await settleWithIo(tester);

      expect(
        find.text(
          'Username must be 1-64 characters: letters, digits or underscore.',
        ),
        findsOneWidget,
      );
      expect(app.config, isNull);
    },
  );

  testWidgets('AW-02b onboarding rejects a malformed public URL', (
    tester,
  ) async {
    await setUpPumpEnv(tester);
    CoreHttp.useTestClient(
      FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}')),
    );
    addTearDown(CoreHttp.reset);
    final app = buildTestAppState(config: null);
    await pumpScreen(
      tester,
      OnboardingScreen(appState: app, mode: OnboardingMode.createNew),
    );
    await settleWithIo(tester);

    await tester.enterText(find.widgetWithText(TextField, 'Username'), 'alice');
    await tester.tap(find.text('Use custom relay settings'));
    await settleWithIo(tester);
    final urlField = find.widgetWithText(
      TextField,
      'Relay public URL (https://relay... or http://127.0.0.1:8787)',
    );
    await tester.scrollUntilVisible(
      urlField,
      200,
      scrollable: find.byType(Scrollable).first,
    );
    await tester.enterText(urlField, 'not-a-url');
    await tester.pump();
    await tester.scrollUntilVisible(
      find.text('Save & open app'),
      200,
      scrollable: find.byType(Scrollable).first,
    );
    await tester.tap(find.text('Save & open app'));
    await settleWithIo(tester);

    expect(
      find.text('Public URL must be an absolute http(s) URL.'),
      findsOneWidget,
    );
    expect(app.config, isNull);
  });

  testWidgets(
      'AW-02c onboarding chooses a relay by itself: only the username is needed',
      (
    tester,
  ) async {
    await setUpPumpEnv(tester);
    final core = FakeCoreRuntime();
    final client = FakeHttpClient(
      defaultResponse: FakeHttpResponse(body: '{}'),
    );
    client.json('GET', '/_fedi3/identity/export', {
      'private_key_pem': 'fixture-key',
      'chat_identity_secret_b64': 'fixture-chat-secret',
    });
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = buildTestAppState(config: null, core: core);
    await pumpScreen(
      tester,
      OnboardingScreen(appState: app, mode: OnboardingMode.createNew),
    );
    await settleWithIo(tester);

    await tester.enterText(find.widgetWithText(TextField, 'Username'), 'alice');
    await tester.scrollUntilVisible(
      find.text('Save & open app'),
      200,
      scrollable: find.byType(Scrollable).first,
    );
    await tester.tap(find.text('Save & open app'));
    await settleWithIo(tester);

    expect(app.config, isNotNull);
    expect(app.config!.username, 'alice');
    expect(app.config!.publicBaseUrl, startsWith('https://'));
    expect(app.config!.domain, Uri.parse(app.config!.publicBaseUrl).host);
    expect(core.startCalls, 1);
  });

  for (final base in [
    'https://fedi3.test',
    'http://127.0.0.1:18787',
    'https://relay.example.test:8443',
  ]) {
    testWidgets('quick login preserves the relay authority for $base', (
      tester,
    ) async {
      await setUpPumpEnv(tester);
      final core = FakeCoreRuntime();
      final client = FakeHttpClient(
        defaultResponse: FakeHttpResponse(body: '{}'),
      );
      final sealed = await IdentitySync.seal({
        'identity_private_key_pem': 'fixture-key',
      }, 'fixture-recovery-key');
      client.json('GET', '/_fedi3/users/bob/identity', sealed);
      CoreHttp.useTestClient(client);
      addTearDown(CoreHttp.reset);
      final app = buildTestAppState(config: null, core: core);
      await pumpScreen(
        tester,
        OnboardingScreen(appState: app, mode: OnboardingMode.loginExisting),
      );
      await tester.pumpAndSettle();

      await tester.enterText(
        find.widgetWithText(TextField, 'Recovery key'),
        'fixture-recovery-key',
      );
      final username = find.widgetWithText(TextField, 'Username');
      await tester.enterText(username, 'bob');
      final url = find.widgetWithText(TextField, 'Instance URL (https://...)');
      await tester.enterText(url, base);
      // A key saved before the relay token became part of it.
      await tester.ensureVisible(find.text('I have two separate codes'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('I have two separate codes'));
      await tester.pump();
      final token = find.widgetWithText(
        TextField,
        'Second code (relay token)',
      );
      await tester.enterText(token, 'abcdefghijklmnop1234');
      await tester.pump();

      await tester.scrollUntilVisible(
        find.text('Connect'),
        200,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.ensureVisible(find.text('Connect'));
      await tester.pumpAndSettle();
      await tester.runAsync(() async {
        await tester.tap(find.text('Connect'));
        await Future<void>.delayed(const Duration(milliseconds: 100));
      });
      await tester.pump();
      for (var i = 0; i < 40 && core.startCalls == 0; i++) {
        await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 10)),
        );
        await tester.pump(const Duration(milliseconds: 20));
      }
      await tester.pumpAndSettle();

      // The account already exists: it is copied before the home opens.
      expect(app.prefs.deviceSyncPending, isTrue);
      expect(
        app.config,
        isNotNull,
        reason: tester
            .widgetList<Text>(find.byType(Text))
            .map((w) => w.data)
            .join(' | '),
      );
      expect(app.config!.username, 'bob');
      expect(app.config!.domain, Uri.parse(base).host);
      expect(app.config!.publicBaseUrl, base);
      expect(
        app.config!.relayWs,
        Uri.parse(base)
            .replace(scheme: base.startsWith('https:') ? 'wss' : 'ws')
            .toString(),
      );
      expect(app.config!.relayToken, 'abcdefghijklmnop1234');
      expect(core.startCalls, 1);
    });
  }

  testWidgets('sign-up shows no token, and the key to keep is one code', (
    tester,
  ) async {
    await setUpPumpEnv(tester);
    final core = FakeCoreRuntime();
    final client = FakeHttpClient(
      defaultResponse: FakeHttpResponse(body: '{}'),
    );
    client.json('GET', '/_fedi3/identity/export', {
      'private_key_pem': 'fixture-key',
      'chat_identity_secret_b64': 'fixture-chat-secret',
    });
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = buildTestAppState(config: null, core: core);
    await pumpScreen(
      tester,
      OnboardingScreen(appState: app, mode: OnboardingMode.createNew),
    );
    await settleWithIo(tester);

    await tester.enterText(find.widgetWithText(TextField, 'Username'), 'alice');
    await tester.scrollUntilVisible(
      find.text('Advanced settings'),
      200,
      scrollable: find.byType(Scrollable).first,
    );
    await tester.tap(find.text('Advanced settings'));
    await settleWithIo(tester);
    expect(find.textContaining('oken'), findsNothing);

    await tester.scrollUntilVisible(
      find.text('Save & open app'),
      200,
      scrollable: find.byType(Scrollable).first,
    );
    await tester.tap(find.text('Save & open app'));
    await settleWithIo(tester);

    final cfg = app.config!;
    final secret = await tester.runAsync(
      () => IdentitySync.hybridRecoverySecret(
        'fixture-key',
        'fixture-chat-secret',
      ),
    );
    expect(find.text('Recovery key'), findsOneWidget);
    expect(find.text('$secret.${cfg.relayToken}'), findsOneWidget);
    expect(find.textContaining('oken'), findsNothing);
    expect(find.text(cfg.internalToken), findsNothing);
    final parsed = IdentitySync.parseRecoveryCode(
      ' $secret.${cfg.relayToken}\n',
    );
    expect(parsed.secret, secret);
    expect(parsed.relayToken, cfg.relayToken);
  });

  testWidgets('an invite-only relay asks for its invite code, then uses it', (
    tester,
  ) async {
    await setUpPumpEnv(tester);
    final core = FakeCoreRuntime();
    final client = FakeHttpClient(
      defaultResponse: FakeHttpResponse(body: '{}'),
    );
    client.json('GET', '/nodeinfo/2.0', {'openRegistrations': false});
    client.json('GET', '/_fedi3/identity/export', {
      'private_key_pem': 'fixture-key',
      'chat_identity_secret_b64': 'fixture-chat-secret',
    });
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = buildTestAppState(config: null, core: core);
    await pumpScreen(
      tester,
      OnboardingScreen(appState: app, mode: OnboardingMode.createNew),
    );
    await settleWithIo(tester);

    final invite = find.byKey(const Key('onboardingInviteCode'));
    expect(invite, findsNothing);
    await tester.enterText(find.widgetWithText(TextField, 'Username'), 'alice');
    Future<void> save() async {
      await tester.scrollUntilVisible(
        find.text('Save & open app'),
        200,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.tap(find.text('Save & open app'));
      await settleWithIo(tester);
    }

    await save();
    expect(app.config, isNull);
    await tester.scrollUntilVisible(
      invite,
      -200,
      scrollable: find.byType(Scrollable).first,
    );
    await tester.enterText(invite, 'operator-invite-code-123');
    await save();

    expect(app.config?.relayToken, 'operator-invite-code-123');
    expect(core.startCalls, 1);
  });
}

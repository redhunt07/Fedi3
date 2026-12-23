/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/core/core_api.dart';
import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/ui_prefs.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/ui/screens/edit_config_screen.dart';
import 'package:fedi3/ui/screens/relays_screen.dart';
import 'package:fedi3/ui/shell.dart';
import 'package:fedi3/ui/widgets/relay_refused_bar.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

void main() {
  test('the refusal follows the answers of the relay', () async {
    bool? answer = false;
    final app = buildTestAppState(
        config: buildTestConfig(), relayTokenCheck: (_) async => answer);
    expect(await app.checkRelayToken(), isFalse, reason: 'core not running');

    await app.startCore();
    await app.runWatchdogOnce();
    expect(app.relayRefused, isTrue);
    answer = null;
    expect(await app.checkRelayToken(), isTrue, reason: 'no clear answer');
    answer = true;
    expect(await app.checkRelayToken(), isFalse);
    app.dispose();
  });

  test('only a 401 asks the relay again', () async {
    var asked = 0;
    final app = buildTestAppState(
      config: buildTestConfig(),
      relayTokenCheck: (_) async {
        asked++;
        return false;
      },
    );
    await app.startCore();
    expect(
        await app.isRelayRefusal(
            CoreApiException(CoreApiErrorKind.timeout, 'timed out')),
        isFalse);
    expect(asked, 0);
    // What the core answers when the relay refuses an upload.
    expect(
        await app.isRelayRefusal(CoreApiException(CoreApiErrorKind.server,
            'store failed: relay upload failed: 401 Unauthorized invalid token',
            statusCode: 502)),
        isTrue);
    expect(asked, 1);
    app.dispose();
  });

  for (final (enabled, refused) in [(true, true), (false, false)]) {
    testWidgets('asks the relay by itself, account enabled: $enabled',
        (tester) async {
      await setUpPumpEnv(tester);
      final client =
          FakeHttpClient(defaultResponse: FakeHttpResponse(statusCode: 404));
      client.json('GET', '/_fedi3/relay/me',
          {'known': true, 'enabled': enabled, 'token_ok': false});
      CoreHttp.useTestClient(client);
      addTearDown(CoreHttp.reset);
      final app = AppState(
        config: buildTestConfig(),
        prefs: UiPrefs.defaults(),
        core: FakeCoreRuntime(),
        watchdogEnabled: false,
      );
      await tester.runAsync(() async {
        await app.startCore();
        expect(await app.checkRelayToken(), refused);
      });
      app.dispose();
    });
  }

  for (final locale in [const Locale('it'), const Locale('en')]) {
    testWidgets('the bar explains the problem and opens the page ($locale)',
        (tester) async {
      await setUpPumpEnv(tester);
      await tester.binding.setSurfaceSize(const Size(320, 700));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      CoreHttp.useTestClient(
          FakeHttpClient(defaultResponse: FakeHttpResponse(statusCode: 404)));
      addTearDown(CoreHttp.reset);
      bool? answer = false;
      final app = buildTestAppState(
          config: buildTestConfig(), relayTokenCheck: (_) async => answer);
      await app.startCore();
      final bar = Scaffold(bottomNavigationBar: RelayRefusedBar(appState: app));
      await pumpScreen(tester, bar, locale: locale, textScale: 2);
      expect(find.byIcon(Icons.cloud_off_outlined), findsNothing);

      await app.checkRelayToken();
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull, reason: 'bar');
      await tester.tap(find.byIcon(Icons.cloud_off_outlined));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull, reason: 'dialog');
      await tester.tap(find.descendant(
          of: find.byType(AlertDialog), matching: find.byType(FilledButton)));
      await settleWithIo(tester);
      expect(find.byType(EditConfigScreen), findsOneWidget);
      expect(tester.takeException(), isNull);

      Navigator.of(tester.element(find.byType(EditConfigScreen))).pop();
      await settleWithIo(tester);
      answer = true;
      await app.checkRelayToken();
      await tester.pumpAndSettle();
      expect(find.byIcon(Icons.cloud_off_outlined), findsNothing);
      await tester.pumpWidget(const SizedBox.shrink());
      app.dispose();
    });
  }

  for (final size in [const Size(1400, 900), const Size(390, 844)]) {
    testWidgets('every section says that the relay refuses, at $size',
        (tester) async {
      await setUpPumpEnv(tester);
      tester.view.physicalSize = size;
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      CoreHttp.useTestClient(FakeHttpClient(
          defaultResponse: FakeHttpResponse(body: '{"items":[],"next":null}')));
      addTearDown(CoreHttp.reset);
      final app = buildTestAppState(
          config: buildTestConfig(), relayTokenCheck: (_) async => false);
      await app.startCore();
      await app.checkRelayToken();
      await pumpScreen(tester, Shell(appState: app));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 500));
      expect(find.text('The relay does not recognize this device'),
          findsOneWidget);
      expect(find.text('Core online'), findsNothing);
      if (size.width > 1000) {
        expect(find.text('Relay access refused'), findsOneWidget);
      }
      expect(tester.takeException(), isNull);
      await tester.pumpWidget(const SizedBox());
      await tester.pump(const Duration(seconds: 3));
      app.dispose();
    });
  }

  testWidgets('the relay page explains the refusal instead of a network issue',
      (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(statusCode: 401));
    client.json('GET', '/_fedi3/relay/peers', {'items': []});
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = buildTestAppState(
        config: buildTestConfig(), relayTokenCheck: (_) async => false);
    await app.startCore();
    await pumpScreen(tester, RelaysScreen(appState: app));
    await tester.pumpAndSettle();
    expect(
        find.text('The relay does not recognize this device'), findsOneWidget);
    expect(find.textContaining('CoreApiException'), findsNothing);
    await tester.pumpWidget(const SizedBox.shrink());
    app.dispose();
  });
}

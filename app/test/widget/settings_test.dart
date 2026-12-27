/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/state/config_store.dart';
import 'package:fedi3/ui/app_root.dart';
import 'package:fedi3/ui/screens/edit_config_screen.dart';
import 'package:fedi3/ui/screens/first_run_screen.dart';
import 'package:fedi3/ui/screens/networking_settings_screen.dart';
import 'package:fedi3/ui/screens/privacy_settings_screen.dart';
import 'package:fedi3/ui/screens/settings_screen.dart';
import 'package:fedi3/ui/widgets/settings_group.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

void main() {
  testWidgets('removing the account from the settings opens the first page',
      (tester) async {
    await setUpPumpEnv(tester);
    tester.view.physicalSize = const Size(500, 3200);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    CoreHttp.useTestClient(
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}')));
    addTearDown(CoreHttp.reset);
    final app = buildTestAppState(config: buildTestConfig());
    await tester.pumpWidget(AppRoot(appState: app));
    await settleWithIo(tester);

    // On a phone the settings are a page above the home.
    tester.state<NavigatorState>(find.byType(Navigator).first).push(
        MaterialPageRoute<void>(builder: (_) => SettingsScreen(appState: app)));
    await settleWithIo(tester);
    final remove = find.text('Remove account from this device');
    await tester.tap(remove);
    await settleWithIo(tester);
    await tester.tap(find.widgetWithText(TextButton, 'Remove account'));
    // Removing an account moves files and rewrites the preferences.
    for (var i = 0; i < 4 && app.config != null; i++) {
      await settleWithIo(tester);
    }

    expect(tester.takeException(), isNull);
    expect(app.config, isNull);
    expect(find.byType(SettingsScreen, skipOffstage: false), findsNothing);
    expect(find.byType(FirstRunScreen).hitTestable(), findsOneWidget);
  });

  testWidgets(
      'AW-10 saving the account screen restarts the core (replaceConfig)',
      (tester) async {
    await setUpPumpEnv(tester);
    final core = FakeCoreRuntime();
    CoreHttp.useTestClient(
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}')));
    addTearDown(CoreHttp.reset);

    final app = buildTestAppState(config: buildTestConfig(), core: core);
    await pumpScreen(tester, EditConfigScreen(appState: app));
    await tester.pumpAndSettle();

    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();

    // P0-12: stop + save + start, so the app is not left with a dead core.
    expect(core.startCalls, 1);
    expect(app.isRunning, isTrue);
    final saved = ConfigStore.load().data!;
    expect(saved['username'], 'alice');
    expect(saved['bind'], '127.0.0.1:8788');
  });

  testWidgets('AW-13 account screen does not overflow at 1.5x text scale',
      (tester) async {
    await setUpPumpEnv(tester);
    CoreHttp.useTestClient(
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}')));
    addTearDown(CoreHttp.reset);

    final app = buildTestAppState(config: buildTestConfig());
    await pumpScreen(
      tester,
      EditConfigScreen(appState: app),
      textScale: 1.5,
    );
    await tester.pumpAndSettle();

    expect(tester.takeException(), isNull);
  });

  testWidgets('saving a settings page keeps the identity of the account',
      (tester) async {
    await setUpPumpEnv(tester);
    CoreHttp.useTestClient(
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}')));
    addTearDown(CoreHttp.reset);
    final config = buildTestConfig().copyWith(
      identityPrivateKeyPem: 'identity',
      chatIdentityPublicB64: 'public',
      chatIdentitySecretB64: 'secret',
      conferenceEnable: true,
      deviceSyncEnable: false,
    );
    for (final Widget Function(AppState) page in [
      (app) => PrivacySettingsScreen(appState: app),
      (app) => EditConfigScreen(appState: app),
    ]) {
      final app = buildTestAppState(config: config);
      await pumpScreen(tester, page(app));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      expect(app.config!.toJson(), config.toJson());
      await tester.pumpWidget(const SizedBox());
    }
  });

  testWidgets('the search finds an option inside another page', (tester) async {
    await setUpPumpEnv(tester);
    CoreHttp.useTestClient(
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}')));
    addTearDown(CoreHttp.reset);
    final app = buildTestAppState(config: buildTestConfig());
    await pumpScreen(tester, SettingsScreen(appState: app));
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(TextField), 'exchange signed');
    await tester.pumpAndSettle();
    final hit = find.byType(SettingsRow);
    expect(hit, findsOneWidget);
    await tester.tap(hit);
    await tester.pumpAndSettle();
    expect(find.byType(NetworkingSettingsScreen), findsOneWidget);
    await tester.pageBack();
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(TextField), 'zzzz');
    await tester.pumpAndSettle();
    expect(find.byType(SettingsRow), findsNothing);
  });

  testWidgets('removing the account asks first and offers the recovery key',
      (tester) async {
    await setUpPumpEnv(tester);
    tester.view.physicalSize = const Size(900, 3200);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    CoreHttp.useTestClient(
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}')));
    addTearDown(CoreHttp.reset);
    final app = buildTestAppState(config: buildTestConfig());
    await pumpScreen(tester, SettingsScreen(appState: app));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Remove account from this device'));
    await tester.pumpAndSettle();
    expect(find.text('Show recovery key'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(app.config, isNotNull);
  });
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/services/follow_import.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/state/config_store.dart';
import 'package:fedi3/state/peer_presence_store.dart';
import 'package:fedi3/ui/app_root.dart';
import 'package:fedi3/ui/screens/first_run_screen.dart';
import 'package:fedi3/ui/screens/follow_import_screen.dart';
import 'package:fedi3/ui/screens/settings_screen.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

class _InstantApi implements FollowImportApi {
  @override
  Future<String> resolve(String account) async {
    if (account.startsWith('gone')) throw StateError('unreachable');
    return 'https://${account.split('@')[1]}/users/${account.split('@')[0]}';
  }

  @override
  Future<String> status(String actorUrl) async => 'none';
  @override
  Future<void> follow(String actorUrl) async {}
}

Future<void> _until(WidgetTester tester, bool Function() done) async {
  for (var i = 0; i < 8 && !done(); i++) {
    await settleWithIo(tester);
  }
}

void main() {
  testWidgets('a second account is added and the first is one tap away',
      (tester) async {
    await setUpPumpEnv(tester);
    ConfigStore.vaultForTesting.clear();
    tester.view.physicalSize = const Size(500, 3200);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    CoreHttp.useTestClient(
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}')));
    addTearDown(CoreHttp.reset);
    final core = FakeCoreRuntime();
    final app = await tester.runAsync(() async {
      final app = await AppState.load(core: core, watchdogEnabled: false);
      await app.saveConfig(buildTestConfig());
      return app;
    });
    await tester.pumpWidget(AppRoot(appState: app!));
    await settleWithIo(tester);

    tester.state<NavigatorState>(find.byType(Navigator).first).push(
        MaterialPageRoute<void>(builder: (_) => SettingsScreen(appState: app)));
    await settleWithIo(tester);
    await tester.tap(find.text('Add an account'));
    await _until(tester, () => app.config == null);

    // The pages of the first account are gone; the way back is offered.
    expect(tester.takeException(), isNull);
    expect(find.byType(SettingsScreen, skipOffstage: false), findsNothing);
    expect(find.byType(FirstRunScreen).hitTestable(), findsOneWidget);
    expect(find.text('Back to one of your accounts'), findsOneWidget);

    await tester.tap(find.text('@alice@example.test'));
    await _until(tester, () => app.config != null);

    expect(tester.takeException(), isNull);
    expect(app.config!.username, 'alice');
    expect(app.otherAccounts, isEmpty);
    expect(find.byType(FirstRunScreen), findsNothing);

    await tester.pumpWidget(const SizedBox.shrink());
    PeerPresenceStore.instance.stop();
    app.dispose();
  });

  testWidgets('a pasted list is counted, followed and summed up',
      (tester) async {
    await setUpPumpEnv(tester);
    tester.view.physicalSize = const Size(500, 2400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final app = buildTestAppState(config: buildTestConfig());
    await app.startCore();
    final job = FollowImport(api: (_) => _InstantApi(), pause: Duration.zero);
    await pumpScreen(tester, FollowImportScreen(appState: app, job: job));

    await tester.enterText(
        find.byType(TextField),
        'a@one.example\nb@two.example\nnot an address\n'
        'gone@three.example');
    await tester.pump();
    expect(find.text('3 accounts found'), findsOneWidget);

    await tester.tap(find.text('Follow 3 accounts'));
    await tester.pumpAndSettle();

    expect(find.text('Import finished'), findsOneWidget);
    expect(find.text('2'), findsOneWidget);
    expect(find.text('@gone@three.example'), findsOneWidget);
    expect(find.text('Retry the ones not reached'), findsOneWidget);

    await tester.tap(find.text('Import another list'));
    await tester.pump();
    expect(find.text('Choose the CSV file'), findsOneWidget);
    app.dispose();
  });
}

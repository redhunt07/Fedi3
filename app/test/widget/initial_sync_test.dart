/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/ui_prefs.dart';
import 'package:fedi3/services/initial_sync.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/ui/screens/initial_sync_screen.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

Map<String, dynamic> _answer(int percent, {bool done = false, String? error}) =>
    {
      'done': done,
      'percent': percent,
      'account': {'done': percent > 45, 'items': 120, 'percent': 100},
      'chat': {'done': done, 'items': 40, 'percent': percent},
      'history': null,
      'error': error,
    };

void main() {
  late FakeHttpClient client;
  late AppState app;

  Future<void> open(WidgetTester tester, Map<String, dynamic> answer) async {
    final dir = await setUpPumpEnv(tester);
    client = FakeHttpClient()
      ..json('POST', '/_fedi3/sync/initial', answer)
      ..json('GET', '/_fedi3/sync/initial', answer);
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    addTearDown(resetStoreOverrides);
    addTearDown(() => app.dispose());
    // Built outside the fake clock: the queue of the preferences runs where it starts.
    await tester.runAsync(() async {
      useTempStores(dir);
      app = buildTestAppState(config: buildTestConfig());
      await app.startCore();
      await InitialSync.begin(app, null);
    });
    await pumpScreen(tester, InitialSyncScreen(appState: app));
  }

  /// Lets [count] questions to the core be asked and answered.
  Future<void> ask(WidgetTester tester, [int count = 1]) async {
    for (var i = 0; i < count; i++) {
      await tester.pump(const Duration(milliseconds: 700));
      await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pump(const Duration(milliseconds: 1));
    }
  }

  /// The preferences are written step by step, between one frame and the next.
  Future<void> opened(WidgetTester tester) async {
    for (var i = 0; i < 60 && app.prefs.deviceSyncPending; i++) {
      await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 10)));
      await tester.pump(const Duration(milliseconds: 20));
    }
    expect(app.prefs.deviceSyncPending, isFalse);
  }

  testWidgets('shows how much is missing and ends when all is copied',
      (tester) async {
    await open(tester, _answer(50));
    await ask(tester, 6);
    expect(find.text('50%'), findsOneWidget);
    expect(find.textContaining('seconds left'), findsOneWidget);
    expect(find.text('Chats and watched stories'), findsOneWidget);
    expect(find.text('Open Fedi3 now'), findsNothing);
    expect(app.prefs.deviceSyncPending, isTrue);

    // The core started again and counts from what is left.
    client.json('GET', '/_fedi3/sync/initial', _answer(10));
    await ask(tester);
    expect(find.text('50%'), findsOneWidget);

    client.json('GET', '/_fedi3/sync/initial', _answer(100, done: true));
    await ask(tester);
    await opened(tester);
    await tester.pumpWidget(const SizedBox.shrink());
  });

  testWidgets('a relay that is down does not lock the app', (tester) async {
    await open(tester, _answer(0, error: 'connection refused'));
    await ask(tester, 2);
    expect(find.textContaining('relay is not answering'), findsOneWidget);
    expect(find.text('Open Fedi3 now'), findsNothing);
    await ask(tester, 21);
    await tester.ensureVisible(find.text('Open Fedi3 now'));
    await tester.tap(find.text('Open Fedi3 now'));
    await opened(tester);
    await tester.pumpWidget(const SizedBox.shrink());
  });

  test('a new device knows which chats were read on the other one', () async {
    final dir = Directory.systemTemp.createTempSync('fedi3_initial_sync_');
    useTempStores(dir);
    addTearDown(resetStoreOverrides);
    final source = UiPrefs.defaults()
        .copyWith(chatThreadSeenMs: {'read': 500}, chatSeenBaselineMs: 100);
    final linked = buildTestAppState(config: buildTestConfig());
    addTearDown(linked.dispose);
    await InitialSync.begin(linked, InitialSync.chatsRead(source));
    expect(linked.prefs.threadSeenMs('read'), 500);
    expect(linked.prefs.threadSeenMs('never opened'), 100);
    expect(linked.prefs.lastNotificationsSeenMs, greaterThan(500));
    // It survives a restart of the app in the middle of the copy.
    final restarted = UiPrefs.fromJson(linked.prefs.toJson());
    expect(restarted.deviceSyncPending, isTrue);
    expect(restarted.threadSeenMs('never opened'), 100);

    // An older version, or a manual login, does not tell: nothing is unread.
    await InitialSync.begin(linked, null);
    expect(linked.prefs.threadSeenMs('never opened'), greaterThan(500));
  });
}

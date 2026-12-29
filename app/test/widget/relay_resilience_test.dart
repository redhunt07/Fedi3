/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/core_config.dart';
import 'package:fedi3/services/relay_capabilities.dart';
import 'package:fedi3/services/relay_resilience.dart';
import 'package:fedi3/state/config_store.dart';
import 'package:fedi3/ui/screens/backup_relay_screen.dart';
import 'package:fedi3/ui/screens/relays_screen.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

ResilienceStatus _reserved(CoreConfig cfg) => ResilienceStatus(
      primaryBase: cfg.publicBaseUrl,
      primaryConnected: true,
      backup: BackupRelayStatus(
          base: cfg.backupRelayUrl ?? '',
          state: 'reserved',
          checkedAt: DateTime.now()),
    );

Future<void> _tapVisible(WidgetTester tester, Finder finder) async {
  await tester.ensureVisible(finder);
  await tester.pumpAndSettle();
  await tester.tap(finder);
  await tester.pumpAndSettle();
}

void main() {
  group('backup relay', () {
    testWidgets('is saved with its own token and reaches the core',
        (tester) async {
      await setUpPumpEnv(tester);
      final core = FakeCoreRuntime();
      final app = buildTestAppState(config: buildTestConfig(), core: core);
      final asked = <String>[];
      await pumpScreen(
          tester,
          BackupRelayScreen(
            appState: app,
            probe: (base, user) async {
              asked.add('$base $user');
              return base.contains('taken')
                  ? RegistrationRefusal.usernameTaken
                  : null;
            },
            loader: (cfg) async => _reserved(cfg),
          ));
      await tester.pumpAndSettle();

      await _tapVisible(tester, find.byKey(const Key('backupRelayOther')));

      // The relay in use cannot back itself up.
      await tester.enterText(
          find.byKey(const Key('backupRelayUrl')), 'https://example.test');
      await _tapVisible(tester, find.byKey(const Key('backupRelaySave')));
      expect(find.byKey(const Key('backupRelayError')), findsOneWidget);

      // A name that belongs to someone else there would fail on the bad day.
      await tester.enterText(
          find.byKey(const Key('backupRelayUrl')), 'https://taken.test');
      await _tapVisible(tester, find.byKey(const Key('backupRelaySave')));
      expect(find.textContaining('belongs to someone else'), findsOneWidget);
      expect(app.config!.hasBackupRelay, isFalse);
      expect(core.startCalls, 0);

      await tester.enterText(
          find.byKey(const Key('backupRelayUrl')), 'backup.test/');
      await _tapVisible(tester, find.byKey(const Key('backupRelaySave')));
      expect(asked.last, 'https://backup.test alice');

      final cfg = app.config!;
      expect(cfg.backupRelayUrl, 'https://backup.test');
      expect(cfg.backupRelayWs, 'wss://backup.test');
      expect(cfg.backupRelayToken!.length, greaterThanOrEqualTo(16));
      expect(cfg.backupRelayToken, isNot(cfg.relayToken));
      // The relay in use is untouched.
      expect(cfg.publicBaseUrl, 'https://example.test');
      final start = jsonDecode(core.lastConfigJson!) as Map<String, dynamic>;
      expect(start['backup_relay']['public_base_url'], 'https://backup.test');
      // The token is a secret: not in the readable configuration file.
      expect(ConfigStore.load().data!.containsKey('backupRelayToken'), isFalse);

      expect(find.text('backup.test'), findsOneWidget);
      expect(find.textContaining('Name reserved'), findsOneWidget);
    });

    testWidgets('moving to it is one confirmed tap', (tester) async {
      await setUpPumpEnv(tester);
      final core = FakeCoreRuntime();
      final app = buildTestAppState(
          config: buildTestConfig().copyWith(
            backupRelayUrl: 'https://backup.test',
            backupRelayWs: 'wss://backup.test',
            backupRelayToken: 'backup-token-0123456789',
          ),
          core: core);
      await pumpScreen(
          tester,
          BackupRelayScreen(
              appState: app,
              probe: (_, __) async => null,
              loader: (cfg) async => _reserved(cfg)));
      await tester.pumpAndSettle();

      await _tapVisible(tester, find.byKey(const Key('backupRelayMoveNow')));
      expect(find.textContaining('@alice@backup.test'), findsOneWidget);
      expect(core.startCalls, 0, reason: 'nothing moves before the answer');
      await tester.tap(find.byKey(const Key('confirmMoveToBackup')));
      await tester.pumpAndSettle();

      final cfg = app.config!;
      expect(cfg.publicBaseUrl, 'https://backup.test');
      expect(cfg.relayToken, 'backup-token-0123456789');
      expect(cfg.previousPublicBaseUrl, 'https://example.test');
      expect(cfg.domain, 'backup.test');
      final start = jsonDecode(core.lastConfigJson!) as Map<String, dynamic>;
      expect(start['previous_public_base_url'], 'https://example.test');
      expect(start['public_base_url'], 'https://backup.test');
    });
  });

  testWidgets('relays screen tells a dead relay and offers the backup',
      (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(statusCode: 404));
    client.json('GET', '/_fedi3/relay/relays', {'relays': []});
    client.json('GET', '/_fedi3/relay/peers', {'items': []});
    client.json('GET', '/_fedi3/resilience', {
      'primary': {
        'base': 'https://example.test',
        'connected': false,
        'down_for_secs': 7200,
        'reachable_now': false,
      },
      'backup': {
        'base': 'https://backup.test',
        'state': 'reserved',
        'checked_ms': 1794100000000,
        'reachable_now': true,
      },
      'anchor': null,
      'old_relay_pending': null,
    });
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final core = FakeCoreRuntime();
    final app = buildTestAppState(
        config: buildTestConfig().copyWith(
          backupRelayUrl: 'https://backup.test',
          backupRelayWs: 'wss://backup.test',
          backupRelayToken: 'backup-token-0123456789',
        ),
        core: core);

    await pumpScreen(tester, RelaysScreen(appState: app));
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('relayOutageCard')), findsOneWidget);
    expect(find.text('example.test has not answered for 2 h'), findsOneWidget);
    expect(find.text('If the relay disappears'), findsOneWidget);
    expect(find.text('backup.test'), findsOneWidget);
    // The app offers the backup relay only, not an address on an own domain.
    expect(find.byKey(const Key('ownDomainRow')), findsNothing);

    await _tapVisible(tester, find.byKey(const Key('relayOutageMove')));
    await tester.tap(find.byKey(const Key('confirmMoveToBackup')));
    await tester.pumpAndSettle();
    expect(app.config!.publicBaseUrl, 'https://backup.test');
    expect(app.config!.previousPublicBaseUrl, 'https://example.test');
  });
}

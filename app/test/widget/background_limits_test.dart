/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:fedi3/services/limits_notice.dart';
import 'package:fedi3/ui/widgets/background_limits.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/pump_app.dart';

void main() {
  test('a limit is told once, and again when it comes back', () async {
    final dir = await Directory.systemTemp.createTemp('fedi3_limits_');
    LimitsNotice.useDirectory(dir);
    addTearDown(() async {
      LimitsNotice.useDirectory(null);
      await dir.delete(recursive: true);
    });
    expect(await LimitsNotice.due({}), isFalse);
    expect(await LimitsNotice.due({'fullScreen'}), isTrue);
    expect(await LimitsNotice.due({'fullScreen'}), isFalse);
    expect(await LimitsNotice.due({'battery', 'fullScreen'}), isTrue);
    expect(await LimitsNotice.due({}), isFalse);
    expect(await LimitsNotice.due({'fullScreen'}), isTrue);
  });

  testWidgets('the notice closes once the user lifted every limit',
      (tester) async {
    await setUpPumpEnv(tester);
    var limits = {'battery', 'fullScreen'};
    await pumpScreen(tester, const Scaffold());
    showDialog<void>(
      context: tester.element(find.byType(Scaffold)),
      builder: (_) =>
          BackgroundLimitsDialog(limits: limits, read: () async => limits),
    );
    await tester.pumpAndSettle();
    expect(find.text('Allow calls with the screen off'), findsOneWidget);
    expect(find.text('Show calls on the locked screen'), findsOneWidget);

    Future<void> comeBack() async {
      for (final state in [
        AppLifecycleState.inactive,
        AppLifecycleState.hidden,
        AppLifecycleState.inactive,
        AppLifecycleState.resumed,
      ]) {
        tester.binding.handleAppLifecycleStateChanged(state);
      }
      await tester.pumpAndSettle();
    }

    limits = {'fullScreen'};
    await comeBack();
    expect(find.text('Allow calls with the screen off'), findsNothing);
    expect(find.text('Show calls on the locked screen'), findsOneWidget);
    limits = {};
    await comeBack();
    expect(find.byType(AlertDialog), findsNothing);
  });
}

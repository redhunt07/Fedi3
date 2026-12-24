/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:fedi3/services/limits_notice.dart';
import 'package:fedi3/ui/screens/background_setup_screen.dart';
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

  /// The page over a home, on a phone that lifts what [grant] says.
  Future<List<String>> pumpSetup(WidgetTester tester, Set<String> limits,
      {bool Function(String limit)? grant}) async {
    await setUpPumpEnv(tester);
    tester.view
      ..physicalSize = const Size(412, 900)
      ..devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final asked = <String>[];
    await pumpScreen(tester, const Scaffold(body: Text('Home')));
    Navigator.of(tester.element(find.text('Home'))).push(
      MaterialPageRoute<void>(
        builder: (_) => BackgroundSetupScreen(
          limits: {...limits},
          read: () async => {...limits},
          lift: (limit) async {
            asked.add(limit);
            if (grant?.call(limit) ?? true) limits.remove(limit);
            // These two open a page of the system.
            return limit != 'battery' && limit != 'fullScreen';
          },
        ),
      ),
    );
    await tester.pumpAndSettle();
    return asked;
  }

  Future<void> comeBack(WidgetTester tester) async {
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

  testWidgets('one button gives everything in turn, then the page closes',
      (tester) async {
    final asked = await pumpSetup(
        tester, {'notifications', 'service', 'battery', 'fullScreen'});
    await tester.tap(find.widgetWithText(FilledButton, 'Allow'));
    await tester.pumpAndSettle();
    expect(asked, ['notifications', 'service', 'battery']);
    expect(find.byIcon(Icons.check_circle_rounded), findsNWidgets(2));
    await comeBack(tester);
    expect(asked.last, 'fullScreen');
    await comeBack(tester);
    expect(find.text('Home'), findsOneWidget);
    expect(find.byType(BackgroundSetupScreen), findsNothing);
  });

  testWidgets('what the user refuses is not asked twice', (tester) async {
    final asked = await pumpSetup(tester, {'notifications', 'battery'},
        grant: (limit) => limit == 'battery');
    await tester.tap(find.widgetWithText(FilledButton, 'Allow'));
    await tester.pumpAndSettle();
    await comeBack(tester);
    await comeBack(tester);
    expect(asked, ['notifications', 'battery']);
    expect(find.byType(BackgroundSetupScreen), findsOneWidget);
    // Back does not skip it by mistake, the small button does.
    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    expect(find.byType(BackgroundSetupScreen), findsOneWidget);
    await tester.tap(find.text('Not now'));
    await tester.pumpAndSettle();
    expect(find.text('Home'), findsOneWidget);
  });

  testWidgets('the page fits a small phone with large text', (tester) async {
    tester.view
      ..physicalSize = const Size(320, 568)
      ..devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await setUpPumpEnv(tester);
    for (final locale in [const Locale('en'), const Locale('it')]) {
      await pumpScreen(
        tester,
        const BackgroundSetupScreen(limits: {'battery'}),
        locale: locale,
        textScale: 2,
      );
      expect(tester.takeException(), isNull);
    }
  });
}

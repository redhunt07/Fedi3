/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/ui/utils/app_sheet.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/pump_app.dart';

void main() {
  testWidgets('a sheet closes the keyboard, which would cover it',
      (tester) async {
    addTearDown(tester.view.resetViewInsets);
    final focus = FocusNode();
    addTearDown(focus.dispose);
    await pumpScreen(
      tester,
      Builder(
        builder: (context) => Scaffold(
            body: Column(children: [
          TextField(focusNode: focus),
          TextButton(
            onPressed: () => showAppSheet<void>(
                context: context, builder: (_) => const Text('sheet')),
            child: const Text('open'),
          ),
        ])),
      ),
    );
    focus.requestFocus();
    await tester.pump();
    tester.view.viewInsets = const FakeViewPadding(bottom: 60);
    await tester.pump();
    expect(tester.testTextInput.isVisible, isTrue);
    await tester.tap(find.text('open'));
    await tester.pumpAndSettle();
    expect(find.text('sheet'), findsOneWidget);
    expect(tester.testTextInput.isVisible, isFalse);
  });
}

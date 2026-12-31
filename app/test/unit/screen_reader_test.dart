/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:dbus/dbus.dart';
import 'package:fedi3/services/screen_reader.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  Map<String, DBusValue> status({required bool enabled, bool reader = false}) =>
      {
        'IsEnabled': DBusBoolean(enabled),
        'ScreenReaderEnabled': DBusBoolean(reader),
      };

  test('only a desktop that says no turns the descriptions off', () {
    expect(ScreenReader.isWanted(status(enabled: false)), isFalse);
    expect(ScreenReader.isWanted(status(enabled: true)), isTrue);
    expect(ScreenReader.isWanted(status(enabled: false, reader: true)), isTrue);
    expect(ScreenReader.isWanted(const {}), isTrue);
  });

  testWidgets('a screen reader started later finds the interface described',
      (tester) async {
    addTearDown(() => ScreenReader.wanted.value = true);
    final handle = tester.ensureSemantics();
    ScreenReader.wanted.value = false;
    await tester.pumpWidget(
      const ScreenReaderScope(
        child: Text('post', textDirection: TextDirection.ltr),
      ),
    );
    expect(find.bySemanticsLabel('post'), findsNothing);

    ScreenReader.wanted.value = true;
    await tester.pump();
    expect(find.bySemanticsLabel('post'), findsOneWidget);
    handle.dispose();
  });
}

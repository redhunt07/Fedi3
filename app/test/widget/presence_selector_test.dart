/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/state/peer_presence_store.dart';
import 'package:fedi3/ui/widgets/presence_selector.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/pump_app.dart';

void main() {
  for (final locale in const [Locale('it'), Locale('en')]) {
    for (final width in [280.0, 340.0, 480.0, 900.0]) {
      for (final selected in PresenceStatus.values) {
        testWidgets(
            'the states are written at one size, $locale $width $selected',
            (tester) async {
          tester.view.physicalSize = const Size(1000, 600);
          tester.view.devicePixelRatio = 1;
          addTearDown(tester.view.reset);
          await pumpScreen(
              tester,
              Center(
                  child: SizedBox(
                      width: width,
                      child: PresenceSelector(
                          selected: selected, onChanged: (_) {}))),
              locale: locale);
          final labels = find.descendant(
              of: find.byType(PresenceSelector), matching: find.byType(Text));
          expect(labels, findsNWidgets(4));
          // As drawn on the screen, after any shrinking.
          final heights = [
            for (var i = 0; i < 4; i++) tester.getRect(labels.at(i)).height
          ];
          for (final height in heights) {
            expect(height, closeTo(heights.first, 0.01));
          }
          final row = tester.getRect(find.byType(PresenceSelector));
          expect(row.width, closeTo(width, 0.01));
          expect(tester.getRect(labels.first).left, greaterThan(row.left));
          expect(tester.getRect(labels.last).right, lessThan(row.right));
          expect(tester.takeException(), isNull);
        });
      }
    }
  }
}

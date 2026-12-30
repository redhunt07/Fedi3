/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/ui/shell.dart';
import 'package:fedi3/ui/theme/misskey_theme.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

void main() {
  for (final brightness in Brightness.values) {
    testWidgets('the bar over the reels is readable, $brightness theme',
        (tester) async {
      await setUpPumpEnv(tester);
      tester.view.physicalSize = const Size(390, 844);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      CoreHttp.useTestClient(FakeHttpClient(
          defaultResponse: FakeHttpResponse(body: '{"items":[],"next":null}')));
      addTearDown(CoreHttp.reset);
      final app =
          buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
      await app.startCore();
      await pumpScreen(tester, Shell(appState: app),
          theme: brightness == Brightness.dark
              ? MisskeyTheme.dark()
              : MisskeyTheme.light());
      await tester.pump();
      final bar = find.byType(NavigationBar);
      await tester.tap(find.descendant(of: bar, matching: find.text('Reels')));
      await tester.pump(const Duration(seconds: 1));

      expect(NavigationBarTheme.of(tester.element(bar)).backgroundColor,
          Colors.black);
      for (final label in ['Reels', 'Home']) {
        final text = find.descendant(of: bar, matching: find.text(label));
        final color = tester
            .renderObject<RenderParagraph>(
                find.descendant(of: text, matching: find.byType(RichText)))
            .text
            .style!
            .color!;
        final icon = find.descendant(
            of: find.ancestor(
                of: text, matching: find.byType(NavigationDestination)),
            matching: find.byType(Icon));
        for (final c in [
          color,
          for (final e in icon.evaluate()) IconTheme.of(e).color!
        ]) {
          expect(Color.alphaBlend(c, Colors.black).computeLuminance(),
              greaterThan(0.3));
        }
      }
      await tester.pumpWidget(const SizedBox());
      await tester.pump(const Duration(seconds: 3));
      app.dispose();
    });
  }
}

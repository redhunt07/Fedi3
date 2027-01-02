/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/ui/screens/chat_thread_screen.dart';
import 'package:fedi3/ui/theme/misskey_theme.dart';
import 'package:fedi3/ui/widgets/over_media.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

double _contrast(Color a, Color b) {
  final x = a.computeLuminance() + 0.05;
  final y = b.computeLuminance() + 0.05;
  return x > y ? x / y : y / x;
}

void main() {
  testWidgets('a field over a white picture is readable with the light theme',
      (tester) async {
    await pumpScreen(
      tester,
      Scaffold(
        backgroundColor: Colors.white,
        body: TextField(
          style: const TextStyle(color: Colors.white),
          decoration: overMediaField('Reply'),
        ),
      ),
      theme: MisskeyTheme.light(),
    );
    final shown =
        tester.widget<InputDecorator>(find.byType(InputDecorator)).decoration;
    expect(shown.filled, isTrue);
    final fill = Color.alphaBlend(shown.fillColor!, Colors.white);
    final hint = Color.alphaBlend(shown.hintStyle!.color!, fill);
    expect(_contrast(Colors.white, fill), greaterThan(4.5));
    expect(_contrast(hint, fill), greaterThan(4.5));
  });

  testWidgets('the empty message bar keeps to one line on a narrow phone',
      (tester) async {
    await setUpPumpEnv(tester);
    tester.view.physicalSize = const Size(320, 640);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    CoreHttp.useTestClient(
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}')));
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(
      tester,
      ChatThreadScreen(appState: app, threadId: 't1', title: 'Bob'),
      locale: const Locale('it'),
      textScale: 1.3,
    );
    await tester.pump(const Duration(milliseconds: 300));
    final empty = tester.getSize(find.byType(TextField)).height;
    await tester.enterText(find.byType(TextField), 'a');
    await tester.pump(const Duration(milliseconds: 300));
    expect(empty, tester.getSize(find.byType(TextField)).height);
    await tester.pumpWidget(const SizedBox());
  });
}

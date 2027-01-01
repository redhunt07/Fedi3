/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/ui/screens/visual_feed_screen.dart';
import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_core.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

void main() {
  testWidgets('composer opens on the camera with a story/reel switch',
      (tester) async {
    await setUpPumpEnv(tester);
    debugDefaultTargetPlatformOverride = TargetPlatform.linux;
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());

    await pumpScreen(tester, VisualComposer(appState: app, kind: 'story'));
    await tester.pumpAndSettle();
    // No camera on the desktop test host: the viewfinder explains it.
    expect(find.textContaining('Camera not available'), findsOneWidget);
    expect(find.text('Tap for a photo, hold for a video'), findsOneWidget);
    expect(find.bySemanticsLabel('Take photo'), findsOneWidget);

    // The buttons of the top bar are at the top.
    expect(tester.getCenter(find.byIcon(Icons.close_rounded)).dy, lessThan(60));

    await tester.tap(find.text('REEL'));
    await tester.pumpAndSettle();
    expect(find.text('Tap or hold to record'), findsOneWidget);
    expect(find.bySemanticsLabel('Record video'), findsOneWidget);

    await tester.pumpWidget(const SizedBox());
    app.dispose();
    debugDefaultTargetPlatformOverride = null;
  });
}

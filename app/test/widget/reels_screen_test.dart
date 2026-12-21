/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/ui/screens/reels_screen.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

void main() {
  testWidgets('reels load only once active, with an empty state on desktop',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient()
      ..json('GET', '/_fedi3/timeline/reels', {'items': []});
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();

    // A shell tab behind another section does not fetch anything.
    await pumpScreen(tester, ReelsScreen(appState: app, active: false));
    await tester.pumpAndSettle();
    expect(client.requestsFor('GET', '/_fedi3/timeline/reels'), isEmpty);

    await pumpScreen(tester, ReelsScreen(appState: app, active: true));
    await tester.pumpAndSettle();
    expect(client.requestsFor('GET', '/_fedi3/timeline/reels'), hasLength(1));
    expect(find.text('No reels yet'), findsOneWidget);
    // Reels are published from the phone app only.
    expect(find.text('Create a reel'), findsNothing);
    expect(find.byIcon(Icons.photo_camera_outlined), findsNothing);

    await tester.pumpWidget(const SizedBox());
    app.dispose();
  });
}

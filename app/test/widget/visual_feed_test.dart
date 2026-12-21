/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/ui/screens/visual_feed_screen.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

void main() {
  testWidgets(
      'desktop visual feeds switch endpoints without publishing controls',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient()
      ..json('GET', '/_fedi3/timeline/stories', {'items': []})
      ..json('GET', '/_fedi3/timeline/reels', {'items': []});
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, VisualFeedScreen(appState: app));
    await tester.pumpAndSettle();

    expect(client.requestsFor('GET', '/_fedi3/timeline/stories'), hasLength(1));
    expect(find.byIcon(Icons.add_circle_outline), findsNothing);
    expect(find.text('No visual posts yet'), findsOneWidget);
    await tester.tap(find.text('Reels'));
    await tester.pumpAndSettle();
    expect(client.requestsFor('GET', '/_fedi3/timeline/reels'), hasLength(1));
    expect(find.byIcon(Icons.add_circle_outline), findsNothing);

    await tester.pumpWidget(const SizedBox());
    app.dispose();
  });
}

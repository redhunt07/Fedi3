/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/state/story_seen_store.dart';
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

  testWidgets('the section shows the reels of the last day', (tester) async {
    await setUpPumpEnv(tester);
    // Sensitive reels stay covered, so no player opens in the test.
    Map<String, dynamic> reel(String user, int hours) => {
          'id': 'https://other.test/users/$user/a/1',
          'type': 'Create',
          'actor': 'https://other.test/users/$user',
          'object': {
            'id': 'https://other.test/users/$user/n/1',
            'type': 'Note',
            'attributedTo': 'https://other.test/users/$user',
            'content': 'caption of $user',
            'sensitive': true,
            'published': DateTime.now()
                .toUtc()
                .subtract(Duration(hours: hours))
                .toIso8601String(),
            'fedi3MediaKind': 'reel',
            'attachment': [
              {
                'type': 'Video',
                'mediaType': 'video/mp4',
                'url': 'https://other.test/$user.mp4'
              }
            ],
          },
        };
    final client = FakeHttpClient()
      ..json('GET', '/_fedi3/timeline/reels', {
        'items': [reel('ann', 25), reel('ben', 23)]
      });
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, ReelsScreen(appState: app));
    for (var i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    expect(client.requestsFor('GET', '/_fedi3/timeline/reels'), hasLength(1));
    expect(find.text('caption of ben').hitTestable(), findsOneWidget);
    // Nothing darkens the video: text and icons carry their own shadow.
    expect(
        find.byWidgetPredicate((w) =>
            w is DecoratedBox &&
            w.decoration is BoxDecoration &&
            (w.decoration as BoxDecoration).gradient != null),
        findsNothing);
    expect(find.text('caption of ann', skipOffstage: false), findsNothing);
    expect(StorySeenStore.contains('https://other.test/users/ben/n/1'), isTrue);

    await tester.pumpWidget(const SizedBox());
    app.dispose();
  });
}

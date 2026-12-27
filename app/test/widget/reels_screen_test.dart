/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/ui_prefs.dart';
import 'package:fedi3/state/story_seen_store.dart';
import 'package:fedi3/ui/screens/reels_screen.dart';
import 'package:fedi3/ui/widgets/comments_panel.dart';
import 'package:media_kit/media_kit.dart';
import 'package:media_kit_video/media_kit_video.dart';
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

  // Sensitive reels stay covered, so no player opens in the test.
  Map<String, dynamic> reel(String user, int hours, {bool covered = true}) => {
        'id': 'https://other.test/users/$user/a/1',
        'type': 'Create',
        'actor': 'https://other.test/users/$user',
        'object': {
          'id': 'https://other.test/users/$user/n/1',
          'type': 'Note',
          'attributedTo': 'https://other.test/users/$user',
          'content': 'caption of $user',
          'sensitive': covered,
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

  testWidgets('the section shows the reels of the last day', (tester) async {
    await setUpPumpEnv(tester);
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

  testWidgets('no player opens or closes while a swipe is going on',
      (tester) async {
    MediaKit.ensureInitialized();
    await setUpPumpEnv(tester);
    final client = FakeHttpClient()
      ..json('GET', '/_fedi3/timeline/reels', {
        'items': [
          for (final user in ['ann', 'ben', 'cat', 'dan'])
            reel(user, 1, covered: false)
        ]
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
    Set<VideoController> open() => {
          for (final video in tester
              .widgetList<Video>(find.byType(Video, skipOffstage: false)))
            video.controller,
        };
    final before = open();
    expect(before, hasLength(2));

    final height = tester.getSize(find.byType(PageView)).height;
    final finger =
        await tester.startGesture(tester.getCenter(find.byType(PageView)));
    for (var i = 0; i < 8; i++) {
      await finger.moveBy(Offset(0, -height / 10));
      await tester.pump(const Duration(milliseconds: 16));
    }
    expect(open(), before);
    await finger.up();
    for (var i = 0; i < 20; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    // The next reel is ready, and the one just left still is.
    expect(open(), hasLength(3));
    expect(open(), containsAll(before));

    await tester.pumpWidget(const SizedBox());
    app.dispose();
  });

  testWidgets('comments open beside the reel, take one more and close',
      (tester) async {
    await setUpPumpEnv(tester);
    tester.view.physicalSize = const Size(400, 800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final comments = [
      {
        'id': 'https://other.test/a/c1',
        'type': 'Create',
        'actor': 'https://other.test/users/cleo',
        'object': {
          'id': 'https://other.test/n/c1',
          'type': 'Note',
          'attributedTo': 'https://other.test/users/cleo',
          'content': '<p>What a <b>night</b></p>',
          'published': '2026-01-01T00:00:00Z',
        },
      }
    ];
    final client = FakeHttpClient()
      ..json('GET', '/_fedi3/timeline/reels', {
        'items': [reel('ben', 1)]
      })
      ..json('GET', '/_fedi3/note/replies', {'items': comments});
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, Scaffold(body: ReelsScreen(appState: app)));
    await tester.pumpAndSettle();

    await tester.tap(find.byTooltip('Comments'));
    await tester.pumpAndSettle();
    expect(find.text('What a night'), findsOneWidget);
    // The reel stays in sight above them.
    final reelBox = tester.getRect(find.byType(PageView));
    expect(reelBox.height, closeTo(800 * 0.36, 1));
    expect(reelBox.bottom,
        lessThanOrEqualTo(tester.getRect(find.byType(CommentsPanel)).top));

    await tester.tap(find.text('Reply'));
    await tester.pump();
    await tester.enterText(find.byType(TextField), 'Agreed');
    await tester.pump();
    await tester.tap(find.byTooltip('Send'));
    await tester.pumpAndSettle();
    expect(
        client.requestBodies.where((body) =>
            body.contains('Agreed') &&
            body.contains('https://other.test/n/c1')),
        hasLength(1));

    // The back button closes the comments first.
    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    expect(find.byType(CommentsPanel), findsNothing);
    expect(tester.getRect(find.byType(PageView)).height, 800);
    await tester.pumpWidget(const SizedBox());
    app.dispose();
  });

  testWidgets('reels open with the popular ones and can go by time',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient()
      ..json('GET', '/_fedi3/timeline/reels', {'items': []});
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, ReelsScreen(appState: app));
    await tester.pumpAndSettle();
    expect(client.lastRequest.url.queryParameters['order'], 'ranked');

    await tester.tap(find.byTooltip('Order'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Most recent'));
    // The choice is written to a file before it takes effect.
    for (var i = 0; i < 20 && app.prefs.reelsOrder != FeedOrder.recent; i++) {
      await settleWithIo(tester);
    }
    await settleWithIo(tester);
    final asked = client.requestsFor('GET', '/_fedi3/timeline/reels');
    expect(asked, hasLength(2));
    expect(asked.last.url.queryParameters.containsKey('order'), isFalse);
    // The home keeps its own order.
    expect(app.prefs.reelsOrder, FeedOrder.recent);
    expect(app.prefs.feedOrder, FeedOrder.highlights);
    await tester.pumpWidget(const SizedBox());
    app.dispose();
  });
}

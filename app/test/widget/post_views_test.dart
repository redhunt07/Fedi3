/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/state/story_seen_store.dart';
import 'package:fedi3/ui/screens/reels_screen.dart';
import 'package:fedi3/ui/screens/story_viewer_screen.dart';
import 'package:fedi3/ui/widgets/person_tile.dart';
import 'package:fedi3/ui/widgets/story_viewers.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

void main() {
  final config = buildTestConfig();
  final self = '${config.publicBaseUrl}/users/${config.username}';
  const ann = 'https://other.test/users/ann';

  Map<String, dynamic> visual(String actor, String kind, {int? views}) {
    final at = DateTime.now().toUtc().subtract(const Duration(minutes: 5));
    return {
      'id': '$actor/$kind/create',
      'type': 'Create',
      'actor': actor,
      'object': {
        'id': '$actor/$kind',
        'type': 'Note',
        'attributedTo': actor,
        'content': '',
        // Covered, so no player opens in the test.
        'sensitive': kind == 'reel',
        'published': at.toIso8601String(),
        'fedi3MediaKind': kind,
        if (views != null) 'fedi3ViewCount': views,
        if (kind == 'story')
          'expiresAt': at.add(const Duration(days: 1)).toIso8601String(),
        'attachment': [
          {
            'type': kind == 'story' ? 'Image' : 'Video',
            'mediaType': kind == 'story' ? 'image/jpeg' : 'video/mp4',
            'url': '$actor/$kind/media',
          }
        ],
      },
    };
  }

  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 6; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
  }

  /// Opens the stories of [actor] with [answer] as their views.
  Future<FakeHttpClient> openStory(
      WidgetTester tester, String actor, Map<String, dynamic> answer) async {
    await setUpPumpEnv(tester);
    addTearDown(StorySeenStore.clear);
    final client = FakeHttpClient();
    client.handler = (request) => FakeHttpResponse(
        body: jsonEncode(request.url.path == '/_fedi3/views'
            ? answer
            : {'items': <Object>[]}));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = buildTestAppState(config: config, core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(
        tester,
        StoryViewerScreen(
          appState: app,
          groups: StoryGroup.fromActivities([visual(actor, 'story')]),
          initialGroup: 0,
        ));
    await settle(tester);
    return client;
  }

  testWidgets('the author sees how many watched a story, and who',
      (tester) async {
    await openStory(tester, self, {
      'count': 2,
      'viewers': [
        {'actor': 'https://other.test/users/bob', 'liked': true},
        {'actor': ann, 'liked': false},
      ],
    });
    await tester.tap(find.text('Seen by 2'));
    await settle(tester);
    expect(find.byType(PersonTile), findsNWidgets(2));
    expect(find.text('Viewers'), findsOneWidget);
    expect(
        find.descendant(
            of: find.byType(PersonTile).first,
            matching: find.byIcon(Icons.favorite_rounded)),
        findsOneWidget);
    // The story waits while the list is open.
    await tester.pump(const Duration(seconds: 20));
    expect(find.byType(StoryViewersList), findsOneWidget);
    expect(find.byType(StoryViewerScreen), findsOneWidget);

    await tester.tapAt(const Offset(20, 20));
    await settle(tester);
    expect(find.byType(StoryViewersList), findsNothing);
    // A swipe up opens it too.
    await tester.fling(
        find.byType(StoryViewerScreen), const Offset(0, -200), 1500);
    await settle(tester);
    expect(find.byType(StoryViewersList), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a story nobody watched yet says so', (tester) async {
    await openStory(tester, self, {'count': 0, 'viewers': <Object>[]});
    await tester.tap(find.text('No views yet'));
    await settle(tester);
    expect(find.textContaining('Only you can see them'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('the stories of others say nothing of their views',
      (tester) async {
    final client = await openStory(tester, ann, {'count': 9});
    expect(find.byType(StoryViewersBar), findsNothing);
    await tester.fling(
        find.byType(StoryViewerScreen), const Offset(0, -200), 1500);
    await settle(tester);
    expect(find.byType(StoryViewersList), findsNothing);
    expect(client.requestsFor('GET', '/_fedi3/views'), isEmpty);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('everybody sees the views of a reel, asked once', (tester) async {
    await setUpPumpEnv(tester);
    addTearDown(StorySeenStore.clear);
    var answers = false;
    final client = FakeHttpClient();
    client.handler = (request) => switch (request.url.path) {
          '/_fedi3/timeline/reels' => FakeHttpResponse(
                body: jsonEncode({
              'items': [visual(ann, 'reel', views: 7)]
            })),
          '/_fedi3/views' when answers =>
            FakeHttpResponse(body: jsonEncode({'count': 12345})),
          '/_fedi3/views' => FakeHttpResponse(statusCode: 404, body: '{}'),
          _ => FakeHttpResponse(body: jsonEncode({'items': <Object>[]})),
        };
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = buildTestAppState(config: config, core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, ReelsScreen(appState: app));
    await settle(tester);
    // Without a fresh number, the one of the feed.
    expect(find.text('7 views'), findsOneWidget);
    expect(client.requestsFor('GET', '/_fedi3/views'), hasLength(1));

    answers = true;
    await pumpScreen(tester, ReelsScreen(key: UniqueKey(), appState: app));
    await settle(tester);
    expect(find.text('12.3K views'), findsOneWidget);
    expect(client.requestsFor('GET', '/_fedi3/views'), hasLength(2));
    await tester.pumpWidget(const SizedBox());
    app.dispose();
  });
}

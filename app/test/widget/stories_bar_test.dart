/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_api.dart';
import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/state/story_seen_store.dart';
import 'package:fedi3/ui/screens/story_viewer_screen.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

void main() {
  testWidgets('shows the live and the call of the other device',
      (tester) async {
    await setUpPumpEnv(tester);
    final config = buildTestConfig();
    final self = '${config.publicBaseUrl}/users/${config.username}';
    var busy = true;
    final client = FakeHttpClient();
    client.handler = (request) => FakeHttpResponse(
            body: jsonEncode(switch (request.url.path) {
          '/_fedi3/timeline/lives' when busy => {
              'items': [
                {
                  'type': 'Create',
                  'actor': self,
                  'object': {
                    'type': 'Note',
                    'attributedTo': self,
                    'fedi3MediaKind': 'live',
                    'fedi3LiveId': 'urn:fedi3:live:x',
                    'fedi3LiveHere': false,
                  },
                }
              ]
            },
          '/_fedi3/devices/activity' => {
              'local': [],
              'remote': [
                if (busy)
                  {
                    'device': 'phone',
                    'activity': {
                      'kind': 'call',
                      'id': 'c',
                      'title': 'Bob',
                      'active': true
                    },
                  },
              ],
            },
          _ => {'items': []},
        }));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = buildTestAppState(config: config, core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, Scaffold(body: StoriesBar(appState: app)));
    for (var i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    expect(find.text('Your live'), findsOneWidget);
    expect(find.text('On a call on another device: Bob'), findsOneWidget);

    busy = false;
    await tester.pump(const Duration(seconds: 21));
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.text('Your live'), findsNothing);
    expect(find.textContaining('On a call'), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  Map<String, dynamic> visual(String user, String kind, Duration age,
      {String id = '1'}) {
    final at = DateTime.now().toUtc().subtract(age);
    final actor = 'https://other.test/users/$user';
    return {
      'id': '$actor/$kind/$id/create',
      'type': 'Create',
      'actor': actor,
      'object': {
        'id': '$actor/$kind/$id',
        'type': 'Note',
        'attributedTo': actor,
        'content': '',
        'published': at.toIso8601String(),
        'fedi3MediaKind': kind,
        if (kind == 'story')
          'expiresAt': at.add(const Duration(days: 1)).toIso8601String(),
        'attachment': [
          {
            'type': kind == 'story' ? 'Image' : 'Video',
            'mediaType': kind == 'story' ? 'image/jpeg' : 'video/mp4',
            'url': '$actor/$kind/$id/media',
          }
        ],
      },
    };
  }

  testWidgets('the tray holds stories only, what is new first', (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient();
    client.handler = (request) => FakeHttpResponse(
            body: jsonEncode(switch (request.url.path) {
          '/_fedi3/timeline/stories' => {
              'items': [
                visual('sara', 'story', const Duration(hours: 3)),
                visual('seen', 'story', const Duration(minutes: 1)),
              ]
            },
          '/_fedi3/timeline/reels' => {
              'items': [visual('rita', 'reel', const Duration(hours: 1))]
            },
          _ => {'items': []},
        }));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    StorySeenStore.add('https://other.test/users/seen/story/1');
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, Scaffold(body: StoriesBar(appState: app)),
        textScale: 2);
    for (var i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    double x(String name) => tester.getTopLeft(find.text(name)).dx;
    // This account, then what is new, then what was already watched.
    expect(x('Create'), lessThan(x('sara')));
    expect(x('sara'), lessThan(x('seen')));
    expect(find.text('rita'), findsNothing);
    expect(client.requestsFor('GET', '/_fedi3/timeline/reels'), isEmpty);
    expect(tester.takeException(), isNull);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a restart keeps what was watched and opens the new story',
      (tester) async {
    await setUpPumpEnv(tester);
    StorySeenStore.clear();
    addTearDown(StorySeenStore.clear);
    final stored = <String>{
      'https://other.test/users/ann/story/1',
      'https://other.test/users/ann/story/2',
    };
    final client = FakeHttpClient();
    client.handler = (request) {
      if (request.url.path == '/_fedi3/stories/seen' &&
          request.method == 'POST') {
        final body = jsonDecode((request as http.Request).body) as Map;
        stored.addAll((body['ids'] as List).cast<String>());
        return FakeHttpResponse(body: '{"ok":true}');
      }
      return FakeHttpResponse(
          body: jsonEncode(switch (request.url.path) {
        '/_fedi3/stories/seen' => {'items': stored.toList()},
        '/_fedi3/timeline/stories' => {
            'items': [
              visual('ann', 'story', const Duration(minutes: 1), id: '3'),
              visual('ann', 'story', const Duration(hours: 1), id: '2'),
              visual('ann', 'story', const Duration(hours: 2), id: '1'),
            ]
          },
        _ => {'items': []},
      }));
    };
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, Scaffold(body: StoriesBar(appState: app)));
    for (var i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    await tester.tap(find.text('ann'));
    for (var i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    // Only the new one was opened, and the core knows it was watched.
    final sent = [
      for (final r in client.requestsFor('POST', '/_fedi3/stories/seen'))
        ...(jsonDecode((r as http.Request).body)['ids'] as List)
    ];
    expect(sent, ['https://other.test/users/ann/story/3']);
    expect(stored, hasLength(3));
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('closing a story twice leaves the home page in place',
      (tester) async {
    await setUpPumpEnv(tester);
    addTearDown(StorySeenStore.clear);
    final client = FakeHttpClient();
    client.handler = (request) => FakeHttpResponse(
            body: jsonEncode(switch (request.url.path) {
          '/_fedi3/timeline/stories' => {
              'items': [visual('ann', 'story', const Duration(minutes: 1))]
            },
          _ => {'items': []},
        }));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, Scaffold(body: StoriesBar(appState: app)));
    Future<void> settle() async {
      for (var i = 0; i < 6; i++) {
        await tester.pump(const Duration(milliseconds: 100));
      }
    }

    // A double click on the close button.
    await settle();
    await tester.tap(find.text('ann'));
    await settle();
    final close = tester.widget<IconButton>(
        find.widgetWithIcon(IconButton, Icons.close_rounded));
    close.onPressed!();
    await tester.pump(const Duration(milliseconds: 50));
    close.onPressed!();
    await settle();
    expect(find.byType(StoriesBar), findsOneWidget);

    // The story ends while it is being closed.
    await tester.tap(find.text('ann'));
    await settle();
    await tester.pump(const Duration(milliseconds: 5350));
    tester
        .widget<IconButton>(
            find.widgetWithIcon(IconButton, Icons.close_rounded))
        .onPressed!();
    await settle();
    expect(find.byType(StoriesBar), findsOneWidget);
    expect(find.byType(StoryViewerScreen), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('dragging a story down closes it, a small drag does not',
      (tester) async {
    await setUpPumpEnv(tester);
    addTearDown(StorySeenStore.clear);
    final client = FakeHttpClient();
    client.handler = (request) => FakeHttpResponse(
            body: jsonEncode(switch (request.url.path) {
          '/_fedi3/timeline/stories' => {
              'items': [
                for (final user in ['ann', 'ben'])
                  visual(user, 'story', const Duration(minutes: 1)),
              ]
            },
          _ => {'items': []},
        }));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, Scaffold(body: StoriesBar(appState: app)));
    Future<void> settle() async {
      for (var i = 0; i < 6; i++) {
        await tester.pump(const Duration(milliseconds: 100));
      }
    }

    await settle();
    final ring = tester.getCenter(find.text('ann'));
    await tester.tap(find.text('ann'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 20));
    // It grows out of the picture of the author.
    final close = find.byIcon(Icons.close_rounded);
    expect((tester.getCenter(close).dx - ring.dx).abs(), lessThan(200));
    await settle();
    // While it fills the screen the page below is not painted.
    expect(find.byType(StoriesBar), findsNothing);

    await tester.drag(find.byType(StoryViewerScreen), const Offset(0, 90));
    await tester.pump();
    expect(find.byType(StoriesBar), findsOneWidget);
    await settle();
    expect(find.byType(StoryViewerScreen), findsOneWidget);
    expect(find.byType(StoriesBar), findsNothing);

    await tester.drag(find.byType(StoryViewerScreen), const Offset(0, 300));
    await settle();
    expect(find.byType(StoryViewerScreen), findsNothing);
    expect(find.byType(StoriesBar), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  test('what the core could not store is stored later, per account', () async {
    StorySeenStore.clear();
    addTearDown(StorySeenStore.clear);
    final client = FakeHttpClient()
      ..json('GET', '/_fedi3/stories/seen', {
        'items': ['other-device']
      })
      ..json('POST', '/_fedi3/stories/seen', {}, statusCode: 503);
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final api = CoreApi(config: buildTestConfig());
    await StorySeenStore.add('here', api: api);
    client.json('POST', '/_fedi3/stories/seen', {'ok': true});
    await StorySeenStore.load(api);
    expect(jsonDecode(client.lastBody), {
      'ids': ['here']
    });
    expect(StorySeenStore.contains('other-device'), isTrue);

    StorySeenStore.clear();
    expect(StorySeenStore.contains('here'), isFalse);
  });
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/ui/screens/timelines_screen.dart';
import 'package:fedi3/ui/widgets/network_error_card.dart';
import 'package:fedi3/ui/widgets/note_card.dart';
import 'package:fedi3/ui/widgets/timeline_activity_card.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

const _timelinePaths = [
  '/_fedi3/timeline/unified',
  '/_fedi3/timeline/home',
  '/_fedi3/timeline/discover',
  '/_fedi3/timeline/dht',
  '/_fedi3/timeline/federated',
];

Future<AppState> _runningApp() async {
  final app =
      buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
  await app.startCore();
  return app;
}

void _routeTimelines(FakeHttpClient client,
    {required int statusCode, required String body}) {
  for (final path in _timelinePaths) {
    client.route(
        'GET', path, FakeHttpResponse(statusCode: statusCode, body: body));
  }
  client.route(
    'GET',
    '/_fedi3/stream',
    FakeHttpResponse(
      headers: const {'content-type': 'text/event-stream'},
      body: '',
    ),
  );
}

void main() {
  testWidgets('an initially empty timeline still polls for new posts',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient();
    _routeTimelines(client, statusCode: 200, body: '{"items":[]}');
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, TimelinesScreen(appState: app));
    await tester.pumpAndSettle();
    final before = client.requestsFor('GET', '/_fedi3/timeline/unified').length;
    await tester.pump(const Duration(seconds: 20));
    await tester.pumpAndSettle();
    expect(client.requestsFor('GET', '/_fedi3/timeline/unified').length,
        greaterThan(before));
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('an empty filtered page keeps pagination available',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient();
    _routeTimelines(client,
        statusCode: 200, body: '{"items":[],"next":"older"}');
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, TimelinesScreen(appState: app));
    await tester.pumpAndSettle();
    expect(find.text('Load more'), findsWidgets);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('AW-03 timeline shows the loading skeleton, not an error',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient()
      ..delay = const Duration(milliseconds: 200)
      ..route(
        'GET',
        '/_fedi3/stream',
        FakeHttpResponse(
            headers: const {'content-type': 'text/event-stream'}, body: ''),
      );
    _routeTimelines(client, statusCode: 200, body: '{"items":[],"next":null}');
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app = await _runningApp();
    await pumpScreen(tester, TimelinesScreen(appState: app));
    await tester.pump();

    // While the request is in flight the screen shows a skeleton, never an
    // error card nor the empty state.
    expect(find.byType(NetworkErrorCard), findsNothing);
    expect(find.text('No items'), findsNothing);

    await tester.pumpAndSettle();
    expect(find.text('No items'), findsWidgets);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('AW-04 timeline shows NetworkErrorCard with retry on failure',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient();
    _routeTimelines(client, statusCode: 500, body: 'boom');
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app = await _runningApp();
    await pumpScreen(tester, TimelinesScreen(appState: app));
    await tester.pumpAndSettle();

    expect(find.byType(NetworkErrorCard), findsWidgets);
    expect(find.text('Retry'), findsWidgets);

    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('AW-05 timeline shows the empty state', (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient();
    _routeTimelines(client, statusCode: 200, body: '{"items":[],"next":null}');
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app = await _runningApp();
    await pumpScreen(tester, TimelinesScreen(appState: app));
    await tester.pumpAndSettle();

    expect(find.text('No items'), findsWidgets);
    expect(find.byType(NetworkErrorCard), findsNothing);

    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('one feed: the filter button chooses the source', (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient();
    _routeTimelines(client, statusCode: 200, body: '{"items":[],"next":null}');
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    int asked(String kind) =>
        client.requestsFor('GET', '/_fedi3/timeline/$kind').length;

    final app = await _runningApp();
    await pumpScreen(tester, TimelinesScreen(appState: app));
    await tester.pumpAndSettle();
    expect(find.byType(TabBar), findsNothing);
    expect(asked('unified'), 1);
    expect([asked('home'), asked('discover'), asked('federated')], [0, 0, 0]);

    await tester.tap(find.byTooltip('Filters'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Following'));
    await tester.pumpAndSettle();
    expect(asked('home'), 1);
    expect(asked('unified'), 1);

    // The active source stays in sight, with the button that removes it.
    expect(find.widgetWithText(InputChip, 'Following'), findsOneWidget);
    await tester.tap(find.byTooltip('Remove filter'));
    await tester.pumpAndSettle();
    expect(find.byType(InputChip), findsNothing);
    expect(asked('unified'), 2);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('content filters combine and show as selected', (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient();
    Map<String, dynamic> post(String id, {bool media = false}) => {
          'id': 'https://other.test/a/$id',
          'type': 'Create',
          'actor': 'https://other.test/users/bob',
          'object': {
            'id': 'https://other.test/n/$id',
            'type': 'Note',
            'attributedTo': 'https://other.test/users/bob',
            'content': id,
            'published': '2026-01-01T00:00:00Z',
            if (media)
              'attachment': [
                {
                  'type': 'Document',
                  'mediaType': 'application/pdf',
                  'url': 'https://other.test/f.pdf'
                }
              ],
          },
        };
    _routeTimelines(client,
        statusCode: 200,
        body: jsonEncode({
          'items': [post('plain'), post('attached', media: true)]
        }));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app = await _runningApp();
    await pumpScreen(tester, TimelinesScreen(appState: app));
    await tester.pumpAndSettle();
    expect(find.byType(TimelineActivityCard), findsNWidgets(2));

    await tester.tap(find.byTooltip('Filters'));
    await tester.pumpAndSettle();
    final media = find.widgetWithText(FilterChip, 'Media');
    await tester.ensureVisible(media);
    await tester.tap(media);
    await tester.pumpAndSettle();
    expect(tester.widget<FilterChip>(media).selected, isTrue);
    await tester.tapAt(const Offset(10, 10));
    await tester.pumpAndSettle();
    expect(find.byType(TimelineActivityCard), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a boost whose post did not arrive shows no addresses',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient();
    Map<String, dynamic> boost(String id, Object object) => {
          'id': 'https://lemmy.test/a/$id',
          'type': 'Announce',
          'actor': 'https://lemmy.test/c/science',
          'object': object,
        };
    _routeTimelines(client,
        statusCode: 200,
        body: jsonEncode({
          'items': [
            boost('missing', 'https://lemmy.test/post/1'),
            boost('read', {
              'id': 'https://lemmy.test/post/2',
              'type': 'Page',
              'attributedTo': 'https://lemmy.test/u/carol',
              'name': 'The title',
              'content': '<p>The text</p>',
              'published': '2026-01-01T00:00:00Z',
            }),
          ]
        }));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app = await _runningApp();
    await pumpScreen(tester, TimelinesScreen(appState: app));
    await tester.pumpAndSettle();
    expect(find.text('Announce'), findsNothing);
    expect(find.textContaining('lemmy.test/post/1'), findsNothing);
    expect(find.byType(NoteCard), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a change elsewhere in the app does not rebuild the posts',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient();
    _routeTimelines(client,
        statusCode: 200,
        body: jsonEncode({
          'items': [
            {
              'id': 'https://remote.test/a/1',
              'type': 'Create',
              'actor': 'https://remote.test/u/carol',
              'object': {
                'id': 'https://remote.test/n/1',
                'type': 'Note',
                'attributedTo': 'https://remote.test/u/carol',
                'content': '<p>The text</p>',
                'published': '2026-01-01T00:00:00Z',
              },
            },
          ]
        }));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app = await _runningApp();
    await pumpScreen(
      tester,
      ListenableBuilder(
        listenable: app,
        builder: (context, _) => TimelinesScreen(appState: app),
      ),
    );
    await tester.pumpAndSettle();
    Widget card() => tester.widget(find.byType(TimelineActivityCard));
    // The cards are made again when the minute changes.
    int minute() => DateTime.now().millisecondsSinceEpoch ~/ 60000;
    var same = false;
    for (var i = 0; i < 2 && !same; i++) {
      final started = minute();
      final before = card();
      app.incrementUnreadChats();
      await tester.pump();
      same = identical(card(), before);
      if (minute() == started) break;
    }
    expect(same, isTrue);

    final before = card();
    await tester.runAsync(() => app.savePrefs(
        app.prefs.copyWith(mediaAutoplay: !app.prefs.mediaAutoplay)));
    await tester.pump();
    expect(identical(card(), before), isFalse);
    await tester.pumpWidget(const SizedBox());
  });
}

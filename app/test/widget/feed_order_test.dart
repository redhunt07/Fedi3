/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/ui_prefs.dart';
import 'package:fedi3/ui/screens/timelines_screen.dart';
import 'package:fedi3/ui/widgets/timeline_activity_card.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

const _unified = '/_fedi3/timeline/unified';

Map<String, dynamic> _post(String id, int hour, {Map<String, dynamic>? rank}) =>
    {
      'id': 'https://other.test/a/$id',
      'type': 'Create',
      'actor': 'https://other.test/users/$id',
      if (rank != null) 'fedi3Rank': rank,
      'object': {
        'id': 'https://other.test/n/$id',
        'type': 'Note',
        'attributedTo': 'https://other.test/users/$id',
        'content': id,
        'published': '2026-01-01T${'$hour'.padLeft(2, '0')}:00:00Z',
      },
    };

/// Ids of the posts on the page, from the top.
List<String> _shown(WidgetTester tester) => [
      for (final card in tester
          .widgetList<TimelineActivityCard>(find.byType(TimelineActivityCard)))
        (card.activity['id'] as String).split('/').last,
    ];

void main() {
  testWidgets('highlights keep the order of the core, most recent only time',
      (tester) async {
    await setUpPumpEnv(tester);
    final recent = [_post('new', 9), _post('popular', 1)];
    final client = FakeHttpClient()
      ..handler = (request) {
        if (request.url.path != _unified) return FakeHttpResponse();
        final ranked = request.url.queryParameters['order'] == 'ranked';
        return FakeHttpResponse(
            body: jsonEncode(ranked
                ? {
                    'items': [
                      _post('popular', 1, rank: {
                        'followed': 6.0,
                        'popularity': 12.34,
                        'reply': 0.0,
                        'burst': -2.0,
                        'trial': false,
                      }),
                      _post('new', 9),
                    ],
                    'newest': [
                      for (final id in ['new', 'popular', 'deep'])
                        'https://other.test/a/$id'
                    ],
                  }
                : {'items': recent}));
      };
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, TimelinesScreen(appState: app));
    await tester.pumpAndSettle();
    expect(_shown(tester), ['popular', 'new']);

    // Found by the periodic check: one is further down in the order, one arrives
    // late, one is new and goes on top. Nothing else moves.
    recent
        .insertAll(0, [_post('fresh', 10), _post('deep', 8), _post('late', 2)]);
    await tester.pump(const Duration(seconds: 20));
    await tester.pumpAndSettle();
    expect(_shown(tester), ['fresh', 'popular', 'new']);

    // The menu says what moved the post, and by how much.
    await tester.tap(find.byTooltip('More actions').at(1));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Why am I seeing this'));
    await tester.pumpAndSettle();
    expect(find.text('+6 h'), findsOneWidget);
    expect(find.text('+12.3 h'), findsOneWidget);
    expect(find.text('-2 h'), findsOneWidget);
    expect(find.text('It is a reply'), findsNothing);
    await tester.tapAt(const Offset(10, 10));
    await tester.pumpAndSettle();

    await tester.tap(find.byTooltip('Filters'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Most recent'));
    // The choice is written to a file before it takes effect.
    for (var i = 0; i < 20 && app.prefs.feedOrder != FeedOrder.recent; i++) {
      await settleWithIo(tester);
    }
    await settleWithIo(tester);
    expect(app.prefs.feedOrder, FeedOrder.recent);
    expect(_shown(tester), ['fresh', 'new', 'deep']);

    // The source is kept too: a switch of account builds the Home again.
    await tester.tap(find.byTooltip('Filters'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Fedi3 network'));
    for (var i = 0; i < 20 && app.prefs.feedSource != 'fedi3'; i++) {
      await settleWithIo(tester);
    }
    expect(app.prefs.feedSource, 'fedi3');
    await tester.pumpWidget(const SizedBox());
    final before = client.requests.length;
    await pumpScreen(tester, TimelinesScreen(appState: app));
    await tester.pumpAndSettle();
    final asked = [
      for (final r in client.requests.skip(before))
        if (r.url.path.contains('/timeline/')) r.url.path
    ];
    expect(asked, contains('/_fedi3/timeline/dht'));
    expect(asked, isNot(contains('/_fedi3/timeline/unified')));
    await tester.pumpWidget(const SizedBox());
  });
}

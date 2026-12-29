/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_api.dart';
import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/state/followed_feeds.dart';
import 'package:fedi3/ui/screens/followed_feeds_screen.dart';
import 'package:fedi3/ui/screens/search_screen.dart';
import 'package:fedi3/ui/screens/timelines_screen.dart';
import 'package:fedi3/ui/widgets/feed_tabs_bar.dart';
import 'package:fedi3/ui/widgets/timeline_activity_card.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

const _anna = 'https://other.test/users/anna';

Map<String, dynamic> _post(String id, int hour) => {
      'id': 'https://other.test/a/$id',
      'type': 'Create',
      'actor': _anna,
      'object': {
        'id': 'https://other.test/n/$id',
        'type': 'Note',
        'attributedTo': _anna,
        'content': id,
        'published': '2026-01-01T${'$hour'.padLeft(2, '0')}:00:00Z',
      },
    };

/// The part of the core that keeps hashtags and lists, as the app sees it.
class _Feeds {
  final tags = <String>[];
  final lists = <String, String>{};
  final members = <String, List<String>>{};

  /// Timelines that were asked, with their parameters.
  final asked = <Uri>[];

  FakeHttpResponse call(http.BaseRequest request) {
    final path = request.url.path;
    final query = request.url.queryParameters;
    final body = request is http.Request && request.body.isNotEmpty
        ? jsonDecode(request.body) as Map<String, dynamic>
        : const <String, dynamic>{};
    Object? answer = const <String, dynamic>{};
    switch ((request.method, path)) {
      case ('GET', '/_fedi3/feeds'):
        answer = {
          'tags': tags,
          'lists': [
            for (final entry in lists.entries)
              {
                'id': entry.key,
                'title': entry.value,
                'members': members[entry.key]!.length,
                if (query['actor'] != null)
                  'member': members[entry.key]!.contains(query['actor']),
              }
          ],
        };
      case ('POST', '/_fedi3/feeds/tags'):
        tags.remove(body['tag']);
        if (body['followed'] == true) tags.insert(0, body['tag'] as String);
      case ('POST', '/_fedi3/feeds/lists'):
        final id = body['id'] as String? ?? 'list${lists.length + 1}';
        if (body['delete'] == true) {
          lists.remove(id);
          members.remove(id);
        } else {
          lists[id] = body['title'] as String;
          members.putIfAbsent(id, () => []);
        }
        answer = {'ok': true, 'id': id};
      case ('GET', '/_fedi3/feeds/lists/members'):
        answer = {'actors': members[query['id']] ?? const <String>[]};
      case ('POST', '/_fedi3/feeds/lists/members'):
        final list = members[body['id']]!..remove(body['actor']);
        if (body['member'] == true) list.insert(0, body['actor'] as String);
      case ('GET', '/_fedi3/timeline/tag'):
        asked.add(request.url);
        answer = {
          'items': [_post('tagged', 5)]
        };
      case ('GET', '/_fedi3/timeline/list'):
        asked.add(request.url);
        answer = {
          'items': [
            if (members[query['id']]?.isNotEmpty ?? false) _post('listed', 6)
          ]
        };
      case ('GET', '/_fedi3/timeline/unified'):
        answer = {
          'items': [_post('home', 7)]
        };
      case ('GET', '/_fedi3/search/users'):
        answer = {
          'items': [
            {
              'id': _anna,
              'type': 'Person',
              'preferredUsername': 'anna',
              'name': 'Anna Bianchi',
              'inbox': '$_anna/inbox',
            }
          ]
        };
    }
    return FakeHttpResponse(body: jsonEncode(answer));
  }
}

Future<(AppState, _Feeds)> _start(WidgetTester tester) async {
  await setUpPumpEnv(tester);
  final feeds = _Feeds();
  CoreHttp.useTestClient(FakeHttpClient()..handler = feeds.call);
  addTearDown(CoreHttp.reset);
  FollowedFeeds.instance.clear();
  addTearDown(FollowedFeeds.instance.clear);
  final app =
      buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
  await app.startCore();
  return (app, feeds);
}

List<String> _shown(WidgetTester tester) => [
      for (final card in tester
          .widgetList<TimelineActivityCard>(find.byType(TimelineActivityCard)))
        (card.activity['id'] as String).split('/').last,
    ];

void main() {
  test('a hashtag is compared without sign and case', () {
    expect(normalizeTag(' #Fedi3 '), 'fedi3');
    expect(normalizeTag('città_2026'), 'città_2026');
    for (final invalid in ['', '#', '#39', '_', 'two words', 'a-b']) {
      expect(normalizeTag(invalid), isNull, reason: invalid);
    }
  });

  testWidgets(
      'the Home of a wide window has no tabs until something is followed',
      (tester) async {
    tester.view.physicalSize = const Size(1400, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final (app, _) = await _start(tester);
    await pumpScreen(tester, TimelinesScreen(appState: app));
    await tester.pumpAndSettle();
    expect(find.byType(FeedTabsBar), findsNothing);
    expect(_shown(tester), ['home']);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('the Home of a phone has the tab of the news beside it',
      (tester) async {
    final (app, _) = await _start(tester);
    await pumpScreen(tester, TimelinesScreen(appState: app));
    await tester.pumpAndSettle();
    final tabs = find.byType(FeedTabsBar);
    expect(
        find.descendant(of: tabs, matching: find.text('Home')), findsOneWidget);
    expect(
        find.descendant(of: tabs, matching: find.text('News')), findsOneWidget);
    expect(_shown(tester), ['home']);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a hashtag followed from the search gets its tab in the Home',
      (tester) async {
    final (app, feeds) = await _start(tester);
    await pumpScreen(
        tester, SearchScreen(appState: app, initialQuery: '#Fedi3'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Follow'));
    await tester.pumpAndSettle();
    expect(feeds.tags, ['fedi3']);
    expect(find.text('Following'), findsOneWidget);
    expect(find.textContaining('has its own tab'), findsOneWidget);

    await pumpScreen(tester, TimelinesScreen(appState: app));
    await tester.pumpAndSettle();
    expect(find.byType(FeedTabsBar), findsOneWidget);
    expect(_shown(tester), ['home']);

    await tester.tap(find.descendant(
        of: find.byType(FeedTabsBar), matching: find.text('fedi3')));
    await tester.pumpAndSettle();
    expect(_shown(tester), ['tagged']);
    expect(feeds.asked.single.queryParameters['tag'], 'fedi3');
    // Stories and filters belong to the Home.
    expect(find.byTooltip('Filters'), findsNothing);

    // Looking for new posts does not ask the relay again.
    await tester.pump(const Duration(seconds: 20));
    await tester.pumpAndSettle();
    expect(feeds.asked.last.queryParameters['net'], '0');

    await tester.tap(find.descendant(
        of: find.byType(FeedTabsBar), matching: find.text('Home')));
    await tester.pumpAndSettle();
    expect(_shown(tester), ['home']);
    expect(find.byTooltip('Filters'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a tab that is removed gives the screen back to the Home',
      (tester) async {
    final (app, feeds) = await _start(tester);
    feeds.tags.add('fedi3');
    await pumpScreen(tester, TimelinesScreen(appState: app));
    await tester.pumpAndSettle();
    await tester.tap(find.descendant(
        of: find.byType(FeedTabsBar), matching: find.text('fedi3')));
    await tester.pumpAndSettle();
    expect(_shown(tester), ['tagged']);

    feeds.tags.clear();
    await tester.runAsync(
        () => FollowedFeeds.instance.load(CoreApi(config: app.config!)));
    await tester.pumpAndSettle();
    expect(
        find.descendant(
            of: find.byType(FeedTabsBar), matching: find.text('fedi3')),
        findsNothing);
    expect(_shown(tester), ['home']);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a list is created, filled, renamed and deleted', (tester) async {
    final (app, feeds) = await _start(tester);
    await pumpScreen(tester, FollowedFeedsScreen(appState: app));
    await tester.pumpAndSettle();
    expect(find.textContaining('No list yet'), findsOneWidget);

    await tester.tap(find.text('New list'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(TextField).last, 'Friends');
    await tester.pumpAndSettle();
    await tester.tap(find.text('Create'));
    await tester.pumpAndSettle();
    expect(feeds.lists.values, ['Friends']);

    // The new list opens on its people, where somebody can be added.
    expect(find.byType(ActorListScreen), findsOneWidget);
    expect(find.text('Nobody here yet'), findsOneWidget);
    await tester.enterText(find.byType(TextField), 'anna');
    await tester.pump(const Duration(milliseconds: 400));
    await tester.pumpAndSettle();
    expect(find.text('Anna Bianchi'), findsOneWidget);
    await tester.tap(find.text('Add'));
    await tester.pumpAndSettle();
    expect(feeds.members['list1'], [_anna]);
    expect(find.text('Remove'), findsOneWidget);

    await tester.pageBack();
    await tester.pumpAndSettle();
    expect(find.text('1 person'), findsOneWidget);

    await tester.tap(find.byTooltip('More actions'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Rename'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(TextField).last, 'Close friends');
    await tester.pumpAndSettle();
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();
    expect(feeds.lists.values, ['Close friends']);
    expect(find.text('Close friends'), findsOneWidget);

    await tester.tap(find.byTooltip('More actions'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Delete list'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Delete list').last);
    await tester.pumpAndSettle();
    expect(feeds.lists, isEmpty);
    expect(find.textContaining('No list yet'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('the tab of a list shows the posts of its people',
      (tester) async {
    final (app, feeds) = await _start(tester);
    feeds.lists['list1'] = 'Friends';
    feeds.members['list1'] = [_anna];
    await pumpScreen(tester, TimelinesScreen(appState: app));
    await tester.pumpAndSettle();
    await tester.tap(find.descendant(
        of: find.byType(FeedTabsBar), matching: find.text('Friends')));
    await tester.pumpAndSettle();
    expect(_shown(tester), ['listed']);
    expect(feeds.asked.single.queryParameters['id'], 'list1');
    expect(find.byTooltip('People of the list'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });
}

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/ui/screens/search_screen.dart';
import 'package:fedi3/ui/widgets/network_error_card.dart';
import 'package:fedi3/ui/widgets/search_filters.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

void main() {
  testWidgets('before typing, a hashtag of the moment starts its search',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient();
    client.handler = (request) => FakeHttpResponse(
        body: request.url.path == '/_fedi3/trending/hashtags'
            ? '{"items":[{"name":"photography","count":42}]}'
            : '{"items":[],"next":null}');
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, SearchScreen(appState: app));
    await tester.pumpAndSettle();
    await tester.tap(find.text('#photography'));
    await tester.pumpAndSettle();
    expect(
        client.requests.any((r) =>
            r.url.path == '/_fedi3/search/notes' &&
            r.url.queryParameters['tag'] == 'photography'),
        isTrue);
  });

  for (final tab in [SearchTab.posts, SearchTab.users]) {
    testWidgets(
        '$tab search shows available results while relay coverage is incomplete',
        (tester) async {
      await setUpPumpEnv(tester);
      final client = FakeHttpClient(
          defaultResponse: FakeHttpResponse(body: '{"items":[]}'));
      client.handler = (request) =>
          request.url.queryParameters['consistency'] == 'full'
              ? FakeHttpResponse(
                  statusCode: 503, body: 'search coverage incomplete')
              : FakeHttpResponse(body: '{"items":[],"next":null}');
      CoreHttp.useTestClient(client);
      addTearDown(CoreHttp.reset);
      final app =
          buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
      await app.startCore();
      await pumpScreen(tester,
          SearchScreen(appState: app, initialQuery: 's', initialTab: tab));
      await tester.pumpAndSettle();
      final path = tab == SearchTab.posts
          ? '/_fedi3/search/notes'
          : '/_fedi3/search/users';
      expect(client.requestsFor('GET', path).last.url.queryParameters['source'],
          'all');
      expect(
          client
              .requestsFor('GET', path)
              .last
              .url
              .queryParameters['consistency'],
          'best');
      expect(find.byType(NetworkErrorCard), findsNothing);
    });
  }

  Map<String, dynamic> post(String id, String text) => {
        'id': 'https://far.example/notes/$id#search',
        'type': 'Create',
        'actor': 'https://far.example/users/bob',
        'object': {
          'id': 'https://far.example/notes/$id',
          'type': 'Note',
          'attributedTo': 'https://far.example/users/bob',
          'content': '<p>$text</p>',
          'published': '2026-05-01T12:00:00Z',
          'to': ['https://www.w3.org/ns/activitystreams#Public'],
        },
      };

  Future<FakeHttpClient> searching(
      WidgetTester tester, Map<String, Object> answers) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{"items":[]}'));
    client.handler = (request) {
      final answer = request.url.path == '/_fedi3/search/notes'
          ? answers[request.url.queryParameters['source']]
          : null;
      return answer is int
          ? FakeHttpResponse(statusCode: answer, body: 'down')
          : FakeHttpResponse(body: jsonEncode(answer ?? {'items': []}));
    };
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, SearchScreen(appState: app, initialQuery: 'ciao'));
    await tester.pumpAndSettle();
    return client;
  }

  Iterable<Map<String, String>> asked(FakeHttpClient client) => client
      .requestsFor('GET', '/_fedi3/search/notes')
      .map((r) => r.url.queryParameters);

  testWidgets('the device answers first, then the whole network',
      (tester) async {
    final client = await searching(tester, {
      'local': {
        'items': [post('1', 'ciao da qui')]
      },
      'all': {
        'items': [post('2', 'ciao dalla rete'), post('1', 'ciao da qui')],
        'next': '1777636800000',
        'network': 'ok',
      },
    });
    expect(asked(client).map((q) => q['source']), ['local', 'all']);
    expect(find.textContaining('ciao dalla rete', findRichText: true),
        findsOneWidget);
    expect(
        find.textContaining('ciao da qui', findRichText: true), findsOneWidget);
    expect(find.byIcon(Icons.cloud_off_rounded), findsNothing);
  });

  for (final down in <Object>[
    503,
    {
      'items': [post('1', 'ciao da qui')],
      'network': 'unavailable',
    },
  ]) {
    testWidgets(
        'without the relay the posts of the device stay, with a notice ($down)',
        (tester) async {
      await searching(tester, {
        'local': {
          'items': [post('1', 'ciao da qui')]
        },
        'all': down,
      });
      expect(find.textContaining('ciao da qui', findRichText: true),
          findsOneWidget);
      expect(find.byIcon(Icons.cloud_off_rounded), findsOneWidget);
      expect(find.byType(NetworkErrorCard), findsNothing);
    });
  }

  testWidgets('the filters are sent as words and removed from their chips',
      (tester) async {
    final client = await searching(tester, {});
    await tester.tap(find.byIcon(Icons.tune_rounded));
    await tester.pumpAndSettle();
    await tester.enterText(
        find.widgetWithText(TextField, 'name or name@server'),
        ' @Bob@far.example ');
    await tester.tap(find.widgetWithText(FilterChip, 'With media'));
    await tester.tap(find.widgetWithText(ChoiceChip, 'Last week'));
    await tester.pumpAndSettle(const Duration(milliseconds: 400));
    final sent = asked(client).last;
    expect(
        sent['q'],
        matches(RegExp(
            r'^ciao from:Bob@far\.example has:media after:\d{4}-\d\d-\d\d$')));
    expect(sent['source'], 'all');

    await tester.tap(find.text('This device only'));
    await tester.pumpAndSettle(const Duration(milliseconds: 400));
    expect(asked(client).last['source'], 'local');
    await tester.tapAt(const Offset(10, 10));
    await tester.pumpAndSettle();

    // Every filter has its chip above the results.
    final chips = find.descendant(
        of: find.byType(ActiveSearchFilters), matching: find.byType(InputChip));
    expect(chips, findsNWidgets(4));
    for (var left = 3; left >= 0; left--) {
      await tester.tap(find.byTooltip('Remove filter').first);
      await tester.pumpAndSettle(const Duration(milliseconds: 400));
      expect(chips, findsNWidgets(left));
    }
    expect(asked(client).last['q'], 'ciao');
    expect(asked(client).last['source'], 'all');
  });

  testWidgets('an account alone is enough to search', (tester) async {
    final client = await searching(tester, {});
    await tester.enterText(find.byType(TextField), '');
    await tester.pumpAndSettle(const Duration(milliseconds: 400));
    final before = asked(client).length;
    await tester.tap(find.byIcon(Icons.tune_rounded));
    await tester.pumpAndSettle();
    await tester.enterText(
        find.widgetWithText(TextField, 'name or name@server'), 'bob');
    await tester.pumpAndSettle(const Duration(milliseconds: 400));
    expect(asked(client).length, greaterThan(before));
    expect(asked(client).last['q'], 'from:bob');
  });
}

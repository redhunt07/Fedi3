/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/note_models.dart';
import 'package:fedi3/model/poll.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/ui/screens/compose_screen.dart';
import 'package:fedi3/ui/screens/scheduled_posts_screen.dart';
import 'package:fedi3/ui/widgets/note_card.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

Future<AppState> _runningApp() async {
  final app =
      buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
  await app.startCore();
  return app;
}

Map<String, dynamic> _question({
  String id = 'https://other.test/notes/poll',
  String author = 'https://other.test/users/bob',
  bool multiple = false,
  int tea = 3,
  int coffee = 1,
  String end = '2999-01-01T00:00:00Z',
  List<String>? voted,
}) =>
    {
      'id': id,
      'type': 'Question',
      'attributedTo': author,
      'content': '<p>Tea or coffee?</p>',
      'published': '2026-10-31T10:00:00Z',
      'endTime': end,
      'votersCount': tea + coffee,
      multiple ? 'anyOf' : 'oneOf': [
        for (final (name, votes) in [('Tea', tea), ('Coffee', coffee)])
          {
            'type': 'Note',
            'name': name,
            'replies': {'type': 'Collection', 'totalItems': votes},
          },
      ],
      if (voted != null) 'fedi3PollVotes': voted,
    };

TimelineItem _item(Map<String, dynamic> object) => TimelineItem(
      activityId: '${object['id']}/activity',
      activityType: 'Create',
      actor: object['attributedTo'] as String,
      note: Note.tryParse(object)!,
      boostedBy: '',
      inReplyToPreview: null,
      quotePreview: null,
    );

FakeHttpClient _client() {
  final client = FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
  CoreHttp.useTestClient(client);
  addTearDown(CoreHttp.reset);
  return client;
}

void _tall(WidgetTester tester) {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(800, 1600);
  addTearDown(tester.view.reset);
}

void main() {
  setUp(PollUpdates.reset);

  test('a poll of Mastodon is read with its totals and the own vote', () {
    final poll = Poll.tryParse(_question(voted: ['Tea']))!;
    expect(poll.multiple, isFalse);
    expect(poll.options.map((o) => (o.name, o.votes)),
        [('Tea', 3), ('Coffee', 1)]);
    expect(poll.share(poll.options.first), 0.75);
    expect(poll.voted, isTrue);
    expect(poll.ended, isFalse);
    expect(
        Poll.tryParse(_question(end: '2020-01-01T00:00:00Z'))!.ended, isTrue);
    expect(
        Poll.tryParse({..._question(), 'closed': '2026-01-01T00:00:00Z'})!
            .ended,
        isTrue);
    expect(Poll.tryParse(_question(multiple: true))!.multiple, isTrue);
    expect(Poll.tryParse({'type': 'Note', 'content': 'x'}), isNull);
    // Without a number of people, the shares are of the votes.
    final bare =
        Poll.tryParse(_question(multiple: true)..remove('votersCount'))!;
    expect(bare.share(bare.options.last), 0.25);
  });

  test('a poll is ready when it has two to six different short options', () {
    PollDraft draft(List<String> options) => PollDraft(options: options);
    expect(draft(['Yes', ' No ', '']).valid, isTrue);
    expect(draft(['Yes', ' No ', '']).cleaned, ['Yes', 'No']);
    expect(draft(['Yes', '']).valid, isFalse);
    expect(draft(['Yes', 'Yes']).valid, isFalse);
    expect(draft(['Yes', 'x' * 51]).valid, isFalse);
    expect(draft(['1', '2', '3', '4', '5', '6', '7']).valid, isFalse);
    final json = PollDraft(
            options: ['A', 'B'],
            multiple: true,
            duration: const Duration(hours: 6))
        .toJson();
    expect(json, {
      'anyOf': ['A', 'B'],
      'fedi3PollExpiresIn': 21600
    });
    final back = PollDraft.fromJson(json)!;
    expect(back.options, ['A', 'B']);
    expect(back.multiple, isTrue);
    expect(back.duration, const Duration(hours: 6));
  });

  testWidgets('a vote is sent with the button and then the results show',
      (tester) async {
    await setUpPumpEnv(tester);
    _tall(tester);
    final client = _client();
    client.json(
        'POST', '/_fedi3/polls/vote', _question(tea: 4, voted: ['Tea']));
    final app = await _runningApp();
    await pumpScreen(
        tester,
        Scaffold(
            body: SingleChildScrollView(
                child: NoteCard(appState: app, item: _item(_question())))));
    await tester.pumpAndSettle();

    expect(find.text('Tea'), findsOneWidget);
    expect(find.text('75%'), findsNothing, reason: 'no results before voting');
    expect(find.textContaining('4 votes'), findsOneWidget);
    final vote = find.widgetWithText(FilledButton, 'Vote');
    expect(tester.widget<FilledButton>(vote).onPressed, isNull);

    await tester.tap(find.text('Tea'));
    await tester.pump();
    expect(client.requestsFor('POST', '/_fedi3/polls/vote'), isEmpty,
        reason: 'choosing is not voting');
    await tester.tap(vote);
    await tester.pumpAndSettle();

    expect(client.requestsFor('POST', '/_fedi3/polls/vote'), hasLength(1));
    expect(jsonDecode(client.lastBody), {
      'poll': 'https://other.test/notes/poll',
      'choices': ['Tea']
    });
    expect(find.text('80%'), findsOneWidget);
    expect(find.text('20%'), findsOneWidget);
    expect(find.byIcon(Icons.check_circle_rounded), findsOneWidget);
    expect(find.widgetWithText(FilledButton, 'Vote'), findsNothing);
    expect(find.textContaining('5 votes'), findsOneWidget);
  });

  testWidgets('a closed poll and the own poll show results only',
      (tester) async {
    await setUpPumpEnv(tester);
    _tall(tester);
    _client();
    final app = await _runningApp();
    final closed = _question(end: '2020-01-01T00:00:00Z');
    final own = _question(
        id: 'https://relay.test/users/alice/objects/1',
        author: app.config!.publicBaseUrl.isEmpty
            ? 'https://relay.test/users/alice'
            : '${app.config!.publicBaseUrl}/users/${app.config!.username}');
    await pumpScreen(
        tester,
        Scaffold(
            body: SingleChildScrollView(
                child: Column(children: [
          NoteCard(appState: app, item: _item(closed)),
          NoteCard(appState: app, item: _item(own)),
        ]))));
    await tester.pumpAndSettle();

    expect(find.widgetWithText(FilledButton, 'Vote'), findsNothing);
    expect(find.text('75%'), findsNWidgets(2));
    expect(find.textContaining('Closed'), findsOneWidget);
    expect(find.textContaining('Several answers'), findsNothing);
    // The totals of the own poll are counted here: nothing to ask again.
    expect(find.byTooltip('Update the results'), findsOneWidget);
  });

  testWidgets('a poll with several answers says so also to who cannot vote',
      (tester) async {
    await setUpPumpEnv(tester);
    _tall(tester);
    _client();
    final app = await _runningApp();
    final closed = _question(end: '2020-01-01T00:00:00Z', multiple: true);
    await pumpScreen(
        tester,
        Scaffold(
            body: SingleChildScrollView(
                child: NoteCard(appState: app, item: _item(closed)))));
    await tester.pumpAndSettle();
    expect(find.textContaining('Several answers'), findsOneWidget);
  });

  testWidgets('the composer publishes a poll once its options are written',
      (tester) async {
    await setUpPumpEnv(tester);
    _tall(tester);
    final client = _client();
    final app = await _runningApp();
    await pumpScreen(tester, ComposeScreen(appState: app));
    await tester.pumpAndSettle();

    await tester.enterText(find.byType(TextField).first, 'Tea or coffee?');
    await tester.tap(find.widgetWithText(ActionChip, 'Poll'));
    await tester.pumpAndSettle();
    final post = find.widgetWithText(FilledButton, 'Post');
    expect(tester.widget<FilledButton>(post).onPressed, isNull,
        reason: 'a poll without options cannot be published');
    expect(find.byTooltip('Attach media'), findsNothing,
        reason: 'a post has media or a poll');

    await tester.enterText(find.widgetWithText(TextField, 'Option 1'), 'Tea');
    await tester.enterText(
        find.widgetWithText(TextField, 'Option 2'), 'Coffee');
    await tester.tap(find.widgetWithText(FilterChip, 'Several answers'));
    await tester.pump();
    expect(tester.widget<FilledButton>(post).onPressed, isNotNull);
    await tester.tap(post);
    for (var i = 0; i < 10; i++) {
      await tester.pump(const Duration(milliseconds: 20));
    }

    expect(client.requestsFor('POST', '/users/alice/outbox'), hasLength(1));
    final object = (jsonDecode(client.requestBodies.last)
        as Map<String, dynamic>)['object'] as Map<String, dynamic>;
    expect(object['type'], 'Question');
    expect(object['anyOf'], ['Tea', 'Coffee']);
    expect(object['fedi3PollExpiresIn'], 86400);
    expect(object.containsKey('oneOf'), isFalse);
  });

  testWidgets('a post with a time goes to the scheduled posts, not the outbox',
      (tester) async {
    await setUpPumpEnv(tester);
    _tall(tester);
    final client = _client();
    final app = await _runningApp();
    await pumpScreen(tester, ComposeScreen(appState: app));
    await tester.pumpAndSettle();

    await tester.enterText(find.byType(TextField).first, 'See you tomorrow');
    await tester.tap(find.widgetWithText(ActionChip, 'Schedule'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('OK'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('OK'));
    await tester.pumpAndSettle();

    final schedule = find.widgetWithText(FilledButton, 'Schedule');
    expect(schedule, findsOneWidget);
    expect(find.widgetWithText(FilledButton, 'Post'), findsNothing);
    final before = DateTime.now();
    await tester.tap(schedule);
    for (var i = 0; i < 10; i++) {
      await tester.pump(const Duration(milliseconds: 20));
    }

    expect(client.requestsFor('POST', '/users/alice/outbox'), isEmpty);
    expect(client.requestsFor('POST', '/_fedi3/scheduled'), hasLength(1));
    final body = jsonDecode(client.requestBodies.last) as Map<String, dynamic>;
    final at = DateTime.parse(body['publish_at'] as String);
    expect(at.isUtc, isTrue);
    expect(at.isAfter(before), isTrue);
    expect(at.difference(before).inMinutes, inInclusiveRange(58, 61));
    expect(body['activity']['object']['content'], contains('See you tomorrow'));
  });

  testWidgets('scheduled posts are listed and can be deleted', (tester) async {
    await setUpPumpEnv(tester);
    _tall(tester);
    final client = _client();
    var items = [
      {
        'id': 'one',
        'publish_at': '2999-05-01T08:30:00Z',
        'failed': false,
        'activity': {
          'type': 'Create',
          'to': ['https://www.w3.org/ns/activitystreams#Public'],
          'object': {
            'type': 'Question',
            'content': '<p>Tea or coffee?</p>',
            'oneOf': ['Tea', 'Coffee'],
            'fedi3PollExpiresIn': 3600,
          },
        },
      },
    ];
    client.handler = (request) {
      if (request.url.path == '/_fedi3/scheduled/delete') items = [];
      return request.url.path == '/_fedi3/scheduled' && request.method == 'GET'
          ? FakeHttpResponse(body: jsonEncode({'items': items}))
          : FakeHttpResponse(body: '{"ok":true}');
    };
    final app = await _runningApp();
    await pumpScreen(tester, ScheduledPostsScreen(appState: app));
    await tester.pumpAndSettle();

    expect(find.text('Tea or coffee?'), findsOneWidget);
    expect(find.text('Poll, 2 options'), findsOneWidget);
    await tester.tap(find.byTooltip('Actions'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Delete'));
    await tester.pumpAndSettle();
    expect(find.text('It will not be published.'), findsOneWidget);
    await tester.tap(find.widgetWithText(FilledButton, 'Delete'));
    await tester.pumpAndSettle();

    final deleted = client.requests
        .indexWhere((r) => r.url.path == '/_fedi3/scheduled/delete');
    expect(jsonDecode(client.requestBodies[deleted]), {'id': 'one'});
    expect(find.text('No scheduled posts'), findsOneWidget);
  });
}

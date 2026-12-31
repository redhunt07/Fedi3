/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/note_models.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/ui/screens/note_detail_screen.dart';
import 'package:fedi3/ui/widgets/note_card.dart';
import 'package:fedi3/ui/widgets/quoted_post_card.dart';
import 'package:fedi3/ui/widgets/reply_composer.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

const _host = 'https://other.test';

Map<String, dynamic> _post(String name, int minute,
        {String? answers, int replies = 0, Map<String, dynamic>? answered}) =>
    {
      'id': '$_host/notes/$name',
      'type': 'Note',
      'attributedTo': '$_host/users/$name',
      'content': '<p>words of $name</p>',
      'published': '2026-10-31T10:${minute.toString().padLeft(2, '0')}:00Z',
      if (answers != null) 'inReplyTo': '$_host/notes/$answers',
      if (answered != null) 'fedi3InReplyToObject': answered,
      if (replies > 0) 'fedi3ReplyCount': replies,
    };

Map<String, dynamic> _create(Map<String, dynamic> post) => {
      'id': '${post['id']}/create',
      'type': 'Create',
      'actor': post['attributedTo'],
      'object': post,
    };

/// A conversation: `root` has the replies `early` and `late`, and `early` has
/// the reply `deep`.
FakeHttpClient _core() {
  final replies = {
    'root': [
      _post('late', 30, answers: 'root'),
      _post('early', 10, answers: 'root', replies: 1),
    ],
    'early': [_post('deep', 20, answers: 'early')],
  };
  final client = FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'))
    ..handler = (request) {
      final query = request.url.queryParameters;
      switch (request.url.path) {
        case '/_fedi3/reactions/actors':
          return FakeHttpResponse(
              body: jsonEncode({
            'items': ['$_host/users/fan-of-${query['type']}']
          }));
        case '/_fedi3/note/replies':
          final name = Uri.parse(query['note']!).pathSegments.last;
          if (query['quotes'] == '1') {
            return FakeHttpResponse(
                body: jsonEncode({
              'items': [_create(_post('quoter', 40))]
            }));
          }
          return FakeHttpResponse(
              body: jsonEncode({
            'items': [
              for (final post in replies[name] ?? const []) _create(post)
            ],
            'fetched': 0,
          }));
        case '/_fedi3/object':
          return query['url'] == '$_host/notes/root'
              ? FakeHttpResponse(body: jsonEncode(_post('root', 0, replies: 2)))
              : FakeHttpResponse(statusCode: 404, body: '{}');
      }
      return FakeHttpResponse(body: '{}');
    };
  CoreHttp.useTestClient(client);
  addTearDown(CoreHttp.reset);
  return client;
}

Future<AppState> _runningApp() async {
  final app =
      buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
  await app.startCore();
  return app;
}

/// The posts on screen, top to bottom, by the name in their text.
List<String> _order(WidgetTester tester) {
  final found = {
    for (final name in ['root', 'early', 'late', 'deep'])
      if (find.text('words of $name', findRichText: true).evaluate().isNotEmpty)
        name: tester
            .getTopLeft(find.text('words of $name', findRichText: true).first)
            .dy,
  };
  return found.keys.toList()..sort((a, b) => found[a]!.compareTo(found[b]!));
}

void main() {
  test('the post answered is read from the post, where the core writes it', () {
    final item = TimelineItem.tryFromActivity(_create(
        _post('early', 10, answers: 'root', answered: _post('root', 0))))!;
    expect(item.inReplyToPreview?['id'], '$_host/notes/root');
    expect(item.note.replyCount, 0);
    expect(Note.tryParse(_post('root', 0, replies: 2))!.replyCount, 2);
  });

  testWidgets('a reply shows the post it answers, and replies only if it has',
      (tester) async {
    await setUpPumpEnv(tester);
    _core();
    final app = await _runningApp();
    final reply = TimelineItem.tryFromActivity(_create(_post('early', 10,
        answers: 'root', replies: 1, answered: _post('root', 0))))!;
    final alone = TimelineItem.tryFromActivity(_create(_post('late', 30)))!;
    await pumpScreen(
        tester,
        SingleChildScrollView(
          child: Column(children: [
            NoteCard(appState: app, item: reply),
            NoteCard(appState: app, item: alone),
          ]),
        ));
    await tester.pump(const Duration(milliseconds: 100));

    expect(
        find.descendant(
            of: find.byType(QuotedPostCard),
            matching: find.text('words of root')),
        findsOneWidget);
    // One post has a reply, the other none: only the first offers them.
    expect(find.text('Show 1 reply'), findsOneWidget);
    expect(find.textContaining('Show'), findsOneWidget);

    await tester.tap(find.text('Show 1 reply'));
    await tester.pumpAndSettle();
    expect(find.text('words of deep', findRichText: true), findsOneWidget);
    expect(find.text('Open the conversation'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('the reply icon counts the replies and opens them with the box',
      (tester) async {
    await setUpPumpEnv(tester);
    _core();
    final app = await _runningApp();
    final post =
        TimelineItem.tryFromActivity(_create(_post('early', 10, replies: 1)))!;
    await pumpScreen(tester,
        SingleChildScrollView(child: NoteCard(appState: app, item: post)));
    await tester.pump(const Duration(milliseconds: 100));

    final icon = find.byIcon(Icons.mode_comment_outlined);
    expect(
        find.descendant(
            of: find.ancestor(of: icon, matching: find.byType(InkResponse)),
            matching: find.text('1')),
        findsOneWidget);
    await tester.tap(icon);
    await tester.pumpAndSettle();
    expect(find.text('words of deep', findRichText: true), findsOneWidget);
    expect(find.byType(ReplyComposer), findsOneWidget);

    await tester.tap(icon.first);
    await tester.pumpAndSettle();
    expect(find.text('words of deep', findRichText: true), findsNothing);
    expect(find.byType(ReplyComposer), findsNothing);
  });

  testWidgets('a tap on a number shows who is behind it, the icon still acts',
      (tester) async {
    await setUpPumpEnv(tester);
    final core = _core();
    final app = await _runningApp();
    final activity = {
      ..._create({..._post('late', 30), 'fedi3QuoteCount': 1}),
      'fedi3ReactionCounts': [
        {'type': 'Like', 'count': 2},
        {'type': 'Announce', 'count': 3},
      ],
    };
    await pumpScreen(
        tester,
        SingleChildScrollView(
            child: NoteCard(
                appState: app,
                item: TimelineItem.tryFromActivity(activity)!,
                rawActivity: activity)));
    await tester.pump(const Duration(milliseconds: 100));

    await tester.tap(find.text('2'));
    await tester.pumpAndSettle();
    expect(find.text('Liked by'), findsOneWidget);
    expect(find.textContaining('fan-of-Like'), findsWidgets);
    // Nothing was liked by looking at who did.
    expect(core.requests.where((r) => r.method == 'POST'), isEmpty);

    await tester.tap(find.text('3'));
    await tester.pumpAndSettle();
    expect(find.text('Liked by'), findsNothing);
    expect(find.text('Boosted by'), findsOneWidget);
    expect(find.textContaining('fan-of-Announce'), findsWidgets);

    await tester.tap(find.text('1'));
    await tester.pumpAndSettle();
    expect(find.text('Quoted by'), findsOneWidget);
    expect(find.text('words of quoter', findRichText: true), findsOneWidget);

    // The same number again closes the list.
    await tester.tap(find.text('1').first);
    await tester.pumpAndSettle();
    expect(find.text('Quoted by'), findsNothing);
    expect(tester.takeException(), isNull);
  });

  testWidgets(
      'a reply whose post never arrived names whom it answers and opens the conversation',
      (tester) async {
    await setUpPumpEnv(tester);
    _core();
    final app = await _runningApp();
    final reply = TimelineItem.tryFromActivity(
        _create(_post('early', 10, answers: 'root')))!;
    await pumpScreen(tester,
        SingleChildScrollView(child: NoteCard(appState: app, item: reply)));
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.text('In reply to other.test'), findsOneWidget);
    // The address of the post is never shown in its place.
    expect(find.textContaining('$_host/notes/root'), findsNothing);

    await tester.tap(find.text('In reply to other.test'));
    await tester.pumpAndSettle();
    expect(find.byType(NoteDetailScreen), findsOneWidget);
  });

  testWidgets(
      'the conversation opens on the post, under the one it answers, in order of time',
      (tester) async {
    await setUpPumpEnv(tester);
    tester.view.physicalSize = const Size(800, 3000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = _core();
    final app = await _runningApp();
    await pumpScreen(
        tester,
        NoteDetailScreen(
            appState: app,
            activity: _create(_post('early', 10, answers: 'root'))));
    await tester.pumpAndSettle();

    // The page opens on the post; the first post of the conversation is above.
    expect(_order(tester), ['early', 'deep', 'late']);
    expect(find.text('2 replies'), findsNothing);
    await tester.drag(find.byType(CustomScrollView), const Offset(0, 600));
    await tester.pumpAndSettle();
    expect(_order(tester), ['root', 'early', 'deep', 'late']);
    expect(find.text('3 replies'), findsOneWidget);
    // The other replies of the conversation were asked to their servers once.
    expect(
        client.requests.where((r) =>
            r.url.path == '/_fedi3/note/replies' &&
            r.url.queryParameters['net'] == '1'),
        hasLength(1));

    await tester.tap(find.text('Oldest first'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Newest first').last);
    await tester.pumpAndSettle();
    // Only the replies to the first post turn: a dialogue reads from its start.
    expect(_order(tester), ['root', 'late', 'early', 'deep']);
    expect(tester.takeException(), isNull);
  });

  testWidgets(
      'a missing earlier post is explained, and asked again if it can be',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = _core();
    final answer = client.handler!;
    var status = 404;
    client.handler = (request) => request.url.path == '/_fedi3/object'
        ? FakeHttpResponse(
            statusCode: status,
            body: status == 200 ? jsonEncode(_post('root', 0)) : '')
        : answer(request);
    final app = await _runningApp();
    Future<void> open() async {
      await pumpScreen(
          tester,
          NoteDetailScreen(
              key: UniqueKey(),
              appState: app,
              activity: _create(_post('early', 10, answers: 'root'))));
      await tester.pumpAndSettle();
    }

    // Deleted, not public, or a story that expired: asking again would not help.
    for (final gone in [404, 410]) {
      status = gone;
      await open();
      expect(find.textContaining('deleted or is not public'), findsOneWidget);
      expect(find.text('Retry'), findsNothing);
    }

    status = 502;
    await open();
    expect(find.textContaining('is not answering now'), findsOneWidget);
    status = 200;
    await tester.tap(find.text('Retry'));
    await tester.pumpAndSettle();
    expect(find.textContaining('is not answering now'), findsNothing);
    await tester.drag(find.byType(CustomScrollView), const Offset(0, 600));
    await tester.pumpAndSettle();
    expect(_order(tester).first, 'root');
  });
}

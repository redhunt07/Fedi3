/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_api.dart';
import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/note_models.dart';
import 'package:fedi3/state/post_updates.dart';
import 'package:fedi3/ui/widgets/note_card.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

const _note = 'https://other.test/notes/1';
const _fox = 'https://other.test/fox.png';

Map<String, dynamic> _activity() => {
      'id': '$_note/create',
      'type': 'Create',
      'actor': 'https://other.test/users/bob',
      'object': {
        'id': _note,
        'type': 'Note',
        'attributedTo': 'https://other.test/users/bob',
        'content': '<p>hello</p>',
        'published': '2026-10-31T10:00:00Z',
        // As the core writes it on a reply of a conversation.
        'fedi3ReactionCounts': [
          {'type': 'Like', 'count': 12},
          {'type': 'EmojiReact', 'content': ':fox:', 'count': 3, 'icon': _fox},
          {'type': 'EmojiReact', 'content': '🎉', 'count': 2},
        ],
      },
    };

void main() {
  setUp(PostUpdates.clear);

  testWidgets(
      'an emoji is given with its picture and taken back, on every card',
      (tester) async {
    await setUpPumpEnv(tester);
    final mine = <Map<String, String>>[];
    final client = FakeHttpClient();
    client.handler = (request) => FakeHttpResponse(
            body: switch (request.url.path) {
          '/_fedi3/reactions/me' => jsonEncode({'emojis': mine}),
          '/_fedi3/reactions/actors' => jsonEncode({
              'items': ['https://other.test/users/ada']
            }),
          _ => '{}',
        });
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    final item = TimelineItem.tryFromActivity(_activity())!;
    await pumpScreen(
        tester,
        SingleChildScrollView(
          child: Column(children: [
            NoteCard(appState: app, item: item),
            NoteCard(appState: app, item: item, style: PostStyle.reply),
          ]),
        ));
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.text('12'), findsNWidgets(2));
    final pictures = tester
        .widgetList<Image>(find.byType(Image))
        .map((i) => i.image)
        .whereType<ResizeImage>()
        .map((i) => (i.imageProvider as NetworkImage).url);
    expect(pictures.where((url) => url == _fox), hasLength(2));

    List<Map<String, dynamic>> sent() => [
          for (final (i, request) in client.requests.indexed)
            if (request.method == 'POST' &&
                request.url.path.endsWith('/outbox'))
              jsonDecode(client.requestBodies[i]) as Map<String, dynamic>,
        ];
    mine.add({'id': 'https://example.test/r/1', 'content': ':fox:'});
    await tester.tap(find.text('3').first);
    await tester.pump(const Duration(milliseconds: 100));
    await tester.pump(const Duration(milliseconds: 100));
    // One more, once, on both cards of the post.
    expect(find.text('4'), findsNWidgets(2));
    expect(sent().single['content'], ':fox:');
    expect((sent().single['tag'] as List).single['icon']['url'], _fox);

    mine.clear();
    // The other card knows that it was given, and takes it back.
    await tester.tap(find.text('4').last);
    await tester.pump(const Duration(milliseconds: 100));
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.text('3'), findsNWidgets(2));
    expect(sent().last['type'], 'Undo');

    // A long press says who, and how many the server does not name.
    await tester.longPress(find.text('3').first);
    await tester.pumpAndSettle();
    expect(find.textContaining('ada'), findsWidgets);
    expect(find.textContaining('and 2 other people'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('a card shows the numbers that arrive after it', (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient();
    client.handler = (request) => FakeHttpResponse(
        body: request.url.path == '/_fedi3/posts/refresh'
            ? jsonEncode({
                'items': {
                  _note: {
                    'replies': 5,
                    'reactions': [
                      {'type': 'Like', 'count': 77}
                    ],
                    'answered': null,
                    'quoted': null,
                  }
                }
              })
            : '{}');
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(
        tester,
        SingleChildScrollView(
            child: NoteCard(
                appState: app,
                item: TimelineItem.tryFromActivity(_activity())!)));
    await tester.pump(const Duration(milliseconds: 100));
    await PostUpdates.refresh(CoreApi(config: app.config!), [_activity()]);
    await tester.pump();
    expect(find.text('77'), findsOneWidget);
    expect(find.text('12'), findsNothing);
    expect(find.text('Show 5 replies'), findsOneWidget);
  });
}

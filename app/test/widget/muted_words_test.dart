/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_api.dart';
import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/state/moderation_store.dart';
import 'package:fedi3/ui/screens/catch_up_screen.dart';
import 'package:fedi3/ui/screens/moderation_settings_screen.dart';
import 'package:fedi3/ui/widgets/catch_up_card.dart';
import 'package:fedi3/ui/widgets/timeline_activity_card.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

const bob = 'https://other.test/users/bob';
const anna = 'https://other.test/users/anna';

Map<String, dynamic> _note(String id, String content) => {
      'id': 'https://other.test/notes/$id',
      'type': 'Note',
      'attributedTo': bob,
      'content': content,
      'published': '2026-10-31T10:00:00Z',
      'tag': [
        {'type': 'Hashtag', 'name': '#Gatti'},
      ],
    };

Map<String, dynamic> _post(String id, String content) => {
      'type': 'Create',
      'id': 'https://other.test/activities/$id',
      'actor': bob,
      'object': _note(id, content),
    };

FakeHttpClient _client({List<String> words = const []}) =>
    FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'))
      ..json('GET', '/_fedi3/blocks', {'actors': <String>[], 'domains': []})
      ..json('GET', '/_fedi3/mutes', {'actors': <String>[]})
      ..json('GET', '/_fedi3/muted_words', {'words': words})
      ..json('POST', '/_fedi3/muted_words', {'ok': true, 'word': '#gatti'})
      ..json('GET', '/users/bob', {
        'type': 'Person',
        'id': bob,
        'preferredUsername': 'bob',
        'name': 'Bob Rossi',
      })
      ..json('GET', '/users/anna', {
        'type': 'Person',
        'id': anna,
        'preferredUsername': 'anna',
        'name': 'Anna Bianchi',
      });

Future<AppState> _app(FakeHttpClient client) async {
  CoreHttp.useTestClient(client);
  addTearDown(CoreHttp.reset);
  addTearDown(ModerationStore.instance.clear);
  final app =
      buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
  await app.startCore();
  return app;
}

List<Object?> _sent(FakeHttpClient client, String path) => [
      for (var i = 0; i < client.requests.length; i++)
        if (client.requests[i].method == 'POST' &&
            client.requests[i].url.path == path)
          client.requestBodies[i].isEmpty
              ? null
              : jsonDecode(client.requestBodies[i]),
    ];

Future<void> _settle(WidgetTester tester) async {
  for (var i = 0; i < 6; i++) {
    await tester.pump(const Duration(milliseconds: 100));
  }
}

void main() {
  testWidgets('a hashtag is muted from the menu of a post, and comes back',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = _client();
    final app = await _app(client);
    await pumpScreen(
      tester,
      Scaffold(
        body: ListView(children: [
          TimelineActivityCard(
              appState: app, activity: _post('1', '<p>foto #Gatti</p>')),
          TimelineActivityCard(
              appState: app,
              activity: _post('2', '<p>i gattini</p>')..['object']['tag'] = []),
        ]),
      ),
    );
    await _settle(tester);
    await tester.tap(find.byIcon(Icons.more_horiz_rounded).first);
    await _settle(tester);
    await tester.tap(find.text('Mute #gatti'));
    await _settle(tester);

    expect(_sent(client, '/_fedi3/muted_words'), [
      {'word': '#gatti', 'muted': true}
    ]);
    // Only the post with the hashtag goes, at once.
    expect(find.textContaining('foto', findRichText: true), findsNothing);
    expect(find.textContaining('gattini', findRichText: true), findsOneWidget);

    await tester.tap(find.text('Undo'));
    await _settle(tester);
    expect(_sent(client, '/_fedi3/muted_words').last,
        {'word': '#gatti', 'muted': false});
    expect(find.textContaining('foto', findRichText: true), findsOneWidget);
  });

  testWidgets('a word never hides the posts of the user', (tester) async {
    await setUpPumpEnv(tester);
    final app = await _app(_client(words: ['gatti']));
    await ModerationStore.instance.loadWords(CoreApi(config: app.config!));
    final config = app.config!;
    final me = '${config.publicBaseUrl}/users/${config.username}';
    final mine = _post('1', '<p>i miei gatti</p>')
      ..['actor'] = me
      ..['object']['attributedTo'] = me;
    await pumpScreen(
      tester,
      Scaffold(
        body: ListView(children: [
          TimelineActivityCard(appState: app, activity: mine),
          TimelineActivityCard(
              appState: app, activity: _post('2', '<p>altri gatti</p>')),
        ]),
      ),
    );
    await _settle(tester);
    expect(find.textContaining('i miei gatti', findRichText: true),
        findsOneWidget);
    expect(
        find.textContaining('altri gatti', findRichText: true), findsNothing);
  });

  testWidgets('the settings add a word and take one back', (tester) async {
    await setUpPumpEnv(tester);
    tester.view.physicalSize = const Size(900, 1800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = _client(words: ['elezioni'])
      ..json('POST', '/_fedi3/muted_words', {'ok': true, 'word': 'calcio'});
    final app = await _app(client);
    await pumpScreen(tester, ModerationSettingsScreen(appState: app));
    await _settle(tester);
    expect(find.text('Muted words and hashtags'), findsOneWidget);
    expect(find.widgetWithText(InputChip, 'elezioni'), findsOneWidget);

    // Nothing to match: said under the field, nothing sent.
    await tester.enterText(find.byType(TextField), ' # ');
    await tester.tap(find.widgetWithText(FilledButton, 'Mute'));
    await _settle(tester);
    expect(find.text('Write a word, a phrase or a #hashtag.'), findsOneWidget);
    expect(_sent(client, '/_fedi3/muted_words'), isEmpty);

    await tester.enterText(find.byType(TextField), '  Calcio ');
    await tester.tap(find.widgetWithText(FilledButton, 'Mute'));
    await _settle(tester);
    expect(_sent(client, '/_fedi3/muted_words'), [
      {'word': 'calcio', 'muted': true}
    ]);
    expect(find.widgetWithText(InputChip, 'calcio'), findsOneWidget);

    client
        .json('POST', '/_fedi3/muted_words', {'ok': true, 'word': 'elezioni'});
    await tester.tap(find.byTooltip('Unmute elezioni'));
    await _settle(tester);
    expect(_sent(client, '/_fedi3/muted_words').last,
        {'word': 'elezioni', 'muted': false});
    expect(find.widgetWithText(InputChip, 'elezioni'), findsNothing);
  });

  testWidgets('what was missed is one card that opens its two groups',
      (tester) async {
    await setUpPumpEnv(tester);
    tester.view.physicalSize = const Size(900, 2400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = _client()
      ..json('GET', '/_fedi3/timeline/catchup', {
        'quiet': [_post('1', '<p>scrivo poco</p>')],
        'shared': [
          {
            'type': 'Announce',
            'id': 'https://other.test/boosts/1',
            'actor': anna,
            'object': _note('2', '<p>da leggere</p>'),
            'fedi3BoostedBy': ['https://other.test/users/carla'],
          }
        ],
      });
    final app = await _app(client);
    await pumpScreen(
      tester,
      Scaffold(body: ListView(children: [CatchUpCard(appState: app)])),
    );
    await _settle(tester);
    expect(find.text('What I missed'), findsOneWidget);
    expect(find.text('1 post from someone who rarely posts'), findsOneWidget);
    expect(find.text('1 post shared by several people'), findsOneWidget);

    await tester.tap(find.text('What I missed'));
    await _settle(tester);
    expect(find.byType(CatchUpScreen), findsOneWidget);
    expect(find.text('They rarely post'), findsOneWidget);
    expect(
        find.textContaining('scrivo poco', findRichText: true), findsOneWidget);
    expect(find.text('Boosted by Anna Bianchi and 1 other'), findsOneWidget);

    await tester.tap(find.text("I'm caught up"));
    await _settle(tester);
    expect(_sent(client, '/_fedi3/timeline/catchup/seen'), hasLength(1));
    expect(find.text('What I missed'), findsNothing);
  });

  testWidgets('with nothing missed there is no card', (tester) async {
    await setUpPumpEnv(tester);
    final client = _client()
      ..json('GET', '/_fedi3/timeline/catchup', {'quiet': [], 'shared': []});
    final app = await _app(client);
    await pumpScreen(
      tester,
      Scaffold(body: Column(children: [CatchUpCard(appState: app)])),
    );
    await _settle(tester);
    expect(find.text('What I missed'), findsNothing);
    expect(tester.getSize(find.byType(CatchUpCard)).height, 0);
  });
}

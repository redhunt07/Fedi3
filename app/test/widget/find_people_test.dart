/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/services/actor_repository.dart';
import 'package:fedi3/services/people_search.dart';
import 'package:fedi3/ui/screens/search_screen.dart';
import 'package:fedi3/ui/widgets/mention_suggestions.dart';
import 'package:fedi3/ui/widgets/rich_composer.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

Map<String, dynamic> person(String user, String name,
        {String host = 'one.example', String? relation}) =>
    {
      'type': 'Person',
      'id': 'https://$host/users/$user',
      'preferredUsername': user,
      'name': name,
      'inbox': 'https://$host/users/$user/inbox',
      if (relation != null) 'fedi3Relation': relation,
    };

void main() {
  late FakeHttpClient client;
  final asked = <Map<String, String>>[];

  void answer({
    List<Map<String, dynamic>> local = const [],
    List<Map<String, dynamic>> network = const [],
    Map<String, Map<String, dynamic>> profiles = const {},
  }) {
    asked.clear();
    client = FakeHttpClient();
    client.handler = (request) {
      if (request.url.path == '/_fedi3/search/users') {
        final query = request.url.queryParameters;
        asked.add(query);
        return FakeHttpResponse(
            body: jsonEncode({
          'items': query['source'] == 'local' ? local : [...local, ...network],
        }));
      }
      final profile = profiles['${request.url}'];
      return profile == null
          ? FakeHttpResponse(statusCode: 404, body: '{}')
          : FakeHttpResponse(body: jsonEncode(profile));
    };
    CoreHttp.useTestClient(client);
    ActorRepository.instance.core = buildTestConfig;
    addTearDown(CoreHttp.reset);
    addTearDown(() => ActorRepository.instance.core = null);
  }

  group('mentionAt', () {
    test('finds the mention at the cursor', () {
      for (final (text, typed) in [
        ('@ma', 'ma'),
        ('ciao @ma', 'ma'),
        ('(@mario@one.ex', 'mario@one.ex'),
        ('riga\n@Zoë', 'Zoë'),
        ('@mario@', 'mario@'),
      ]) {
        expect(mentionAt(text, text.length)?.typed, typed, reason: text);
      }
      expect(mentionAt('ciao @mario e altri', 8), (start: 5, typed: 'ma'));
    });

    test('an e-mail address and a finished mention are no mention', () {
      for (final text in [
        'io@posta',
        '@',
        'ciao @ma ',
        'https://a.example/@ma',
        '',
      ]) {
        expect(mentionAt(text, text.length), isNull, reason: text);
      }
      expect(mentionAt('@ma', -1), isNull);
    });
  });

  test('a piece of the name or of the address matches a person', () {
    final mario = ActorProfile.tryParse(person('mrossi', 'Mario Rossi'))!;
    for (final typed in ['mar', '@mro', 'mrossi@one', 'rossi mario', '']) {
      expect(mario.matches(typed), isTrue, reason: typed);
    }
    expect(mario.matches('mrossi@two'), isFalse);
    expect(mario.beginsWith('ross'), isTrue);
    expect(mario.beginsWith('ario'), isFalse);
  });

  test('who is known comes first and bare addresses are completed', () async {
    const bare = 'https://key.example/users/9marx';
    const other = 'https://key.example/users/7mar';
    answer(
      local: [person('marta', 'Marta', relation: 'following')],
      network: [
        person('marco', 'Marco', host: 'two.example'),
        for (final id in [bare, other])
          {'type': 'Person', 'id': id, 'preferredUsername': id.split('/').last},
      ],
      profiles: {
        bare: {...person('lumar', 'Lù Mar', host: 'key.example'), 'id': bare},
        other: {...person('bob', 'Bob', host: 'key.example'), 'id': other},
      },
    );
    final steps = await PeopleSearch(buildTestConfig()).find('@mar').toList();
    expect(steps.first.people.map((p) => p.name), ['Marta']);
    expect(steps.first.complete, isFalse);
    expect(steps.last.people.map((p) => p.name), ['Marta', 'Marco', 'Lù Mar']);
    expect(steps.last.complete, isTrue);
  });

  testWidgets('the search finds people with a piece of the @name',
      (tester) async {
    await setUpPumpEnv(tester);
    answer(local: [person('mrossi', 'Mario Rossi')]);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(
        tester,
        SearchScreen(
            appState: app, initialQuery: '@mro', initialTab: SearchTab.users));
    await tester.pumpAndSettle();
    expect(find.textContaining('@mrossi@one.example', findRichText: true),
        findsOneWidget);
  });

  Future<TextEditingController> editor(WidgetTester tester,
      {bool network = true}) async {
    await setUpPumpEnv(tester);
    final text = TextEditingController();
    addTearDown(text.dispose);
    await pumpScreen(
        tester,
        Scaffold(
            body:
                SingleChildScrollView(child: RichComposer(controller: text))));
    return text;
  }

  testWidgets('a mention is completed with a tap', (tester) async {
    answer(
      local: [person('mrossi', 'Mario Rossi')],
      network: [person('marco', 'Marco', host: 'two.example')],
    );
    final text = await editor(tester);
    await tester.enterText(find.byType(TextField), 'ciao @ma');
    await tester.pump(const Duration(milliseconds: 250));
    await tester.pumpAndSettle();
    expect(find.text('@mrossi@one.example'), findsOneWidget);
    await tester.tap(find.text('@marco@two.example'));
    await tester.pumpAndSettle();
    expect(text.text, 'ciao @marco@two.example ');
    expect(text.selection.baseOffset, text.text.length);
    expect(find.text('@mrossi@one.example'), findsNothing);
    // The cursor is still in the text.
    expect(tester.testTextInput.isVisible, isTrue);
  });

  testWidgets('a mention is completed from the keyboard', (tester) async {
    answer(local: [person('marta', 'Marta'), person('mario', 'Mario')]);
    final text = await editor(tester);
    await tester.enterText(find.byType(TextField), '@m');
    await tester.pump(const Duration(milliseconds: 250));
    await tester.pumpAndSettle();
    // One letter is not sent to the relay.
    expect(asked.map((q) => q['source']), ['local']);
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(text.text, '@mario@one.example ');

    await tester.enterText(find.byType(TextField), '@mar');
    await tester.pump(const Duration(milliseconds: 250));
    await tester.pumpAndSettle();
    expect(find.text('@marta@one.example'), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();
    expect(find.text('@marta@one.example'), findsNothing);
    expect(text.text, '@mar');
  });

  testWidgets('in a chat the members come first and the relay is not asked',
      (tester) async {
    answer(local: [person('marta', 'Marta', relation: 'following')]);
    await setUpPumpEnv(tester);
    final text = TextEditingController();
    final focus = FocusNode();
    addTearDown(text.dispose);
    addTearDown(focus.dispose);
    await pumpScreen(
        tester,
        Scaffold(
          body: Align(
            alignment: Alignment.bottomCenter,
            child: MentionSuggestions(
              controller: text,
              focusNode: focus,
              network: false,
              first: [ActorProfile.tryParse(person('zmarco', 'Marco'))!],
              child: TextField(controller: text, focusNode: focus),
            ),
          ),
        ));
    await tester.enterText(find.byType(TextField), '@mar');
    await tester.pump(const Duration(milliseconds: 250));
    await tester.pumpAndSettle();
    expect(asked.map((q) => q['source']), ['local']);
    final first = tester.getRect(find.text('@zmarco@one.example'));
    final second = tester.getRect(find.text('@marta@one.example'));
    expect(first.top, lessThan(second.top));
    // The field is at the bottom of the screen: the list opens above it.
    expect(second.bottom,
        lessThanOrEqualTo(tester.getRect(find.byType(TextField)).bottom));
  });
}

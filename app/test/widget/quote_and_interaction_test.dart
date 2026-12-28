/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/interaction.dart';
import 'package:fedi3/model/note_models.dart';
import 'package:fedi3/model/scheduled_post.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/ui/screens/compose_screen.dart';
import 'package:fedi3/ui/screens/privacy_settings_screen.dart';
import 'package:fedi3/ui/widgets/note_card.dart';
import 'package:fedi3/ui/widgets/quoted_post_card.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

const _bob = 'https://other.test/users/bob';
const _quoted = 'https://other.test/notes/1';

Future<AppState> _runningApp() async {
  final app =
      buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
  await app.startCore();
  return app;
}

Map<String, dynamic> _post({Map<String, dynamic> more = const {}}) => {
      'id': _quoted,
      'type': 'Note',
      'attributedTo': _bob,
      'content': '<p>The original words</p>',
      'published': '2026-10-31T10:00:00Z',
      ...more,
    };

TimelineItem _item(Map<String, dynamic> post) => TimelineItem.tryFromActivity({
      'id': 'https://other.test/activities/1',
      'type': 'Create',
      'actor': post['attributedTo'],
      'object': post,
    })!;

FakeHttpClient _core() {
  final client = FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
  CoreHttp.useTestClient(client);
  addTearDown(CoreHttp.reset);
  return client;
}

/// The post that the editor sent to the outbox.
Map<String, dynamic> _sentPost(FakeHttpClient client) {
  final create = [
    for (final body in client.requestBodies)
      if (body.contains('"Create"')) jsonDecode(body) as Map
  ].single;
  return (create['object'] as Map).cast<String, dynamic>();
}

Future<void> _send(WidgetTester tester) async {
  await tester.tap(find.widgetWithText(FilledButton, 'Post'));
  for (var i = 0; i < 10; i++) {
    await tester.pump(const Duration(milliseconds: 20));
  }
}

void main() {
  test('a quote is read in the words of every server, without its last line',
      () {
    for (final key in ['quote', 'quoteUrl', 'quoteUri', '_misskey_quote']) {
      expect(Note.tryParse(_post(more: {key: _quoted}))!.quoteUrl, _quoted);
    }
    const mastodon =
        '<p>Read this</p><p class="quote-inline">RE: <a href="$_quoted">$_quoted</a></p>';
    const misskey =
        '<p>Read this<span class="quote-inline"><br><br>RE: <a href="$_quoted">$_quoted</a></span></p>';
    for (final content in [mastodon, misskey]) {
      final note = Note.tryParse(
          _post(more: {'content': content, 'quoteUrl': _quoted}))!;
      expect(note.contentHtml, isNot(contains('RE:')), reason: content);
      expect(note.contentHtml, contains('Read this'));
    }
    // A post that quotes nothing keeps what it says.
    expect(Note.tryParse(_post(more: {'content': mastodon}))!.contentHtml,
        contains('RE:'));
  });

  test('what the author allows comes from the core, open when it says nothing',
      () {
    expect(Note.tryParse(_post())!.interaction.canQuote, isTrue);
    final limited = Note.tryParse(_post(more: {
      'fedi3Interaction': {
        'reply': false,
        'quote': true,
        'replyAudience': 'followers',
        'quoteAudience': 'something new',
      },
    }))!
        .interaction;
    expect(limited.canReply, isFalse);
    expect(limited.canQuote, isTrue);
    expect(limited.replyAudience, InteractionAudience.followers);
    expect(limited.quoteAudience, InteractionAudience.everyone);
  });

  testWidgets('a post shows the post it quotes and can be quoted in turn',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = _core();
    final app = await _runningApp();
    final item = _item({
      ..._post(),
      'id': 'https://other.test/notes/2',
      'content': '<p>Look at this</p>',
      'quoteUrl': _quoted,
      'fedi3QuoteObject': _post(),
    });
    await pumpScreen(tester,
        SingleChildScrollView(child: NoteCard(appState: app, item: item)));
    await tester.pump(const Duration(milliseconds: 100));
    expect(
        find.descendant(
            of: find.byType(QuotedPostCard),
            matching: find.text('The original words')),
        findsOneWidget);

    await tester.tap(find.byTooltip('Quote'));
    await tester.pumpAndSettle();
    expect(find.byType(ComposeScreen), findsOneWidget);
    expect(
        find.descendant(
            of: find.byType(QuotedPostCard),
            matching: find.text('Look at this')),
        findsOneWidget);
    await tester.enterText(find.byType(TextField).first, 'My two cents');
    await tester.pump();
    await _send(tester);
    final sent = _sentPost(client);
    expect(sent['quoteUrl'], 'https://other.test/notes/2');
    expect(sent.containsKey('interactionPolicy'), isFalse);
  });

  testWidgets('a quote can be dropped and the post goes out on its own',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = _core();
    final app = await _runningApp();
    await pumpScreen(
        tester, ComposeScreen(appState: app, quoting: Note.tryParse(_post())));
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Remove the quote'));
    await tester.pump();
    expect(find.byType(QuotedPostCard), findsNothing);
    await tester.enterText(find.byType(TextField).first, 'Just me');
    await tester.pump();
    await _send(tester);
    expect(_sentPost(client).containsKey('quoteUrl'), isFalse);
  });

  testWidgets('a post that refuses replies and quotes offers neither',
      (tester) async {
    await setUpPumpEnv(tester);
    _core();
    final app = await _runningApp();
    final item = _item(_post(more: {
      'fedi3Interaction': {
        'reply': false,
        'quote': false,
        'replyAudience': 'followers',
        'quoteAudience': 'limited',
      },
    }));
    await pumpScreen(tester,
        SingleChildScrollView(child: NoteCard(appState: app, item: item)));
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.byTooltip('Quote'), findsNothing);
    expect(find.byTooltip('Reply'), findsNothing);
    await tester.tap(find.byTooltip('Only followers of the author can reply'));
    await tester.pump();
    expect(find.byType(TextField), findsNothing);
  });

  testWidgets('the author chooses who replies and who quotes a new post',
      (tester) async {
    await setUpPumpEnv(tester);
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(400, 900);
    addTearDown(tester.view.reset);
    final client = _core();
    final app = await _runningApp();
    await pumpScreen(tester, ComposeScreen(appState: app));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Replies and quotes'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Followers only').first);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Nobody'));
    await tester.pumpAndSettle();
    await tester.tapAt(const Offset(200, 20));
    await tester.pumpAndSettle();
    expect(
        find.text('Replies: Followers only · Quotes: Nobody'), findsOneWidget);

    await tester.enterText(find.byType(TextField).first, 'Among friends');
    await tester.pump();
    await _send(tester);
    final me = app.config!.publicBaseUrl;
    final policy = _sentPost(client)['interactionPolicy'] as Map;
    expect((policy['canReply'] as Map)['automaticApproval'].single,
        allOf(startsWith(me), endsWith('/followers')));
    final quoters = (policy['canQuote'] as Map)['automaticApproval'] as List;
    expect(quoters.single, allOf(startsWith(me), isNot(contains('followers'))));
  });

  testWidgets('a new post starts from the choice kept in the privacy settings',
      (tester) async {
    await setUpPumpEnv(tester);
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(400, 900);
    addTearDown(tester.view.reset);
    final client = _core();
    final app = await _runningApp();
    await pumpScreen(tester, PrivacySettingsScreen(appState: app));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Who can quote the post'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Only people who follow you'));
    // The preferences are written to the disk.
    for (var i = 0;
        i < 20 &&
            app.prefs.defaultQuoteAudience != InteractionAudience.followers;
        i++) {
      await settleWithIo(tester);
    }
    await tester.tapAt(const Offset(200, 20));
    await tester.pumpAndSettle();
    expect(app.prefs.defaultQuoteAudience, InteractionAudience.followers);
    expect(app.prefs.defaultReplyAudience, InteractionAudience.everyone);

    await pumpScreen(tester, ComposeScreen(appState: app));
    await tester.pumpAndSettle();
    expect(find.text('Quotes: Followers only'), findsOneWidget);
    // A post that is not public cannot be quoted: only replies are chosen.
    await tester.tap(find.text('Public'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Followers only'));
    await tester.pumpAndSettle();
    expect(find.text('Replies and quotes'), findsOneWidget);
    await tester.enterText(find.byType(TextField).first, 'For followers');
    await tester.pump();
    await _send(tester);
    expect(_sentPost(client).containsKey('interactionPolicy'), isFalse);
  });

  testWidgets('a refusal of the author is told in plain words', (tester) async {
    await setUpPumpEnv(tester);
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(400, 2000);
    addTearDown(tester.view.reset);
    final client = FakeHttpClient();
    client.handler = (request) => request.url.path.endsWith('/outbox')
        ? FakeHttpResponse(
            statusCode: 403,
            body:
                'interaction_refused: the author does not let this post be quoted')
        : FakeHttpResponse(body: '{}');
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(
        tester, ComposeScreen(appState: app, quoting: Note.tryParse(_post())));
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(TextField).first, 'May I?');
    await tester.pump();
    await _send(tester);
    await tester.pumpAndSettle();
    expect(
        find.text('The author limited who can reply to this post or quote it.'),
        findsOneWidget);
    expect(find.byType(ComposeScreen), findsOneWidget);
  });

  test('a scheduled post opened again keeps its quote and who can answer', () {
    final post = ScheduledPost(
      id: 's1',
      publishAt: DateTime(2027),
      activity: const {
        'to': ['https://www.w3.org/ns/activitystreams#Public'],
        'object': {
          'type': 'Note',
          'quoteUrl': 'https://example.social/notes/1',
          'interactionPolicy': {
            'canReply': {
              'automaticApproval': ['https://me.example/users/me/followers']
            },
            'canQuote': {
              'automaticApproval': ['https://me.example/users/me']
            },
          },
        },
      },
    );
    expect(post.quoteUrl, 'https://example.social/notes/1');
    expect(post.replyAudience, InteractionAudience.followers);
    expect(post.quoteAudience, InteractionAudience.limited);
    final plain =
        ScheduledPost(id: 's2', publishAt: DateTime(2027), activity: const {});
    expect(plain.quoteUrl, isNull);
    expect(plain.replyAudience, InteractionAudience.everyone);
  });
}

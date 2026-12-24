/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:html/dom.dart' as dom;
import 'package:fedi3/ui/utils/html_links.dart';
import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/note_models.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/ui/screens/media_viewer_screen.dart';
import 'package:fedi3/ui/screens/timelines_screen.dart';
import 'package:fedi3/ui/utils/reselect.dart';
import 'package:fedi3/ui/utils/time_ago.dart';
import 'package:fedi3/ui/widgets/feed_video.dart';
import 'package:fedi3/ui/widgets/inline_media_tile.dart';
import 'package:fedi3/ui/widgets/note_card.dart';
import 'package:fedi3/ui/widgets/skeleton.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

Map<String, dynamic> _note(String text,
        {int minute = 0, bool sensitive = false, bool photo = false}) =>
    {
      'id': 'https://other.test/n/$text',
      'type': 'Note',
      'attributedTo': 'https://other.test/users/bob',
      'content': '<p>$text</p>',
      'published': DateTime.utc(2026, 1, 1, 12, minute).toIso8601String(),
      if (sensitive) ...{'sensitive': true, 'summary': 'Careful'},
      if (photo)
        'attachment': [
          {
            'type': 'Document',
            'mediaType': 'image/jpeg',
            'url': 'https://other.test/media/$text.jpg',
          }
        ],
    };

Map<String, dynamic> _post(String text, {int minute = 0}) => {
      'id': 'https://other.test/a/$text',
      'type': 'Create',
      'actor': 'https://other.test/users/bob',
      'object': _note(text, minute: minute),
    };

/// A core with two pages of posts, to which [fresh] ones can be added.
class _Feed {
  final client = FakeHttpClient();
  final fresh = <Map<String, dynamic>>[];
  final cursors = <String?>[];
  Duration? delay;

  void install() {
    client.handler = (request) async {
      if (request.url.path == '/_fedi3/stream') {
        return FakeHttpResponse(
            headers: const {'content-type': 'text/event-stream'}, body: '');
      }
      if (request.url.path != '/_fedi3/timeline/unified') {
        return FakeHttpResponse(body: '{"items":[]}');
      }
      final cursor = request.url.queryParameters['cursor'];
      cursors.add(cursor);
      if (delay != null) await Future<void>.delayed(delay!);
      return FakeHttpResponse(
        body: jsonEncode(cursor == null
            ? {
                'items': [
                  ...fresh,
                  for (var i = 0; i < 20; i++) _post('first$i', minute: 50 - i),
                ],
                'next': 'older',
              }
            : {
                'items': [
                  for (var i = 0; i < 20; i++) _post('older$i', minute: 20 - i),
                ],
              }),
      );
    };
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
  }
}

Future<AppState> _runningApp() async {
  final app =
      buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
  await app.startCore();
  return app;
}

void _phone(WidgetTester tester) {
  tester.view.physicalSize = const Size(400, 800);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
}

Finder _text(String text) => find.textContaining(text, findRichText: true);

ScrollController _controller(WidgetTester tester) => tester
    .widget<CustomScrollView>(find.byType(CustomScrollView).first)
    .controller!;

void main() {
  testWidgets('older posts load before the end of the list', (tester) async {
    await setUpPumpEnv(tester);
    _phone(tester);
    final feed = _Feed()..install();
    await pumpScreen(tester, TimelinesScreen(appState: await _runningApp()));
    await tester.pumpAndSettle();
    expect(feed.cursors, [null]);

    final scroll = _controller(tester);
    scroll.jumpTo(scroll.position.maxScrollExtent -
        scroll.position.viewportDimension * 2);
    await tester.pumpAndSettle();
    expect(feed.cursors, [null, 'older']);
    scroll.jumpTo(scroll.position.maxScrollExtent);
    await tester.pumpAndSettle();
    expect(_text('older'), findsWidgets);
    // Nothing is left to ask for.
    expect(feed.cursors, [null, 'older']);
    expect(find.text('Load more'), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('refreshing keeps the posts on screen', (tester) async {
    await setUpPumpEnv(tester);
    _phone(tester);
    final feed = _Feed()..install();
    await pumpScreen(tester, TimelinesScreen(appState: await _runningApp()));
    await tester.pumpAndSettle();

    feed.delay = const Duration(seconds: 2);
    feed.fresh.add(_post('newest', minute: 59));
    await tester.fling(_text('first0'), const Offset(0, 400), 1000);
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    expect(_text('first0'), findsOneWidget);
    expect(find.byType(Skeleton), findsNothing);
    await tester.pumpAndSettle();
    expect(_text('newest'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('new posts wait in the pill while reading', (tester) async {
    await setUpPumpEnv(tester);
    _phone(tester);
    final feed = _Feed()..install();
    await pumpScreen(tester, TimelinesScreen(appState: await _runningApp()));
    await tester.pumpAndSettle();

    final scroll = _controller(tester)..jumpTo(500);
    await tester.pumpAndSettle();
    feed.fresh.add(_post('newest', minute: 59));
    await tester.pump(const Duration(seconds: 20));
    await tester.pumpAndSettle();
    // The post being read does not move.
    expect(scroll.offset, 500);
    expect(find.text('1 new post'), findsOneWidget);

    await tester.tap(find.text('1 new post'));
    await tester.pumpAndSettle();
    expect(scroll.offset, 0);
    expect(_text('newest'), findsOneWidget);
    expect(find.text('1 new post'), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('the button of the section goes back to the top', (tester) async {
    await setUpPumpEnv(tester);
    _phone(tester);
    _Feed().install();
    final signal = ReselectSignal();
    addTearDown(signal.dispose);
    await pumpScreen(
        tester,
        SectionReselect(
          signal: signal,
          child: TimelinesScreen(appState: await _runningApp()),
        ));
    await tester.pumpAndSettle();
    final scroll = _controller(tester)..jumpTo(900);
    await tester.pumpAndSettle();
    signal.emit();
    await tester.pumpAndSettle();
    expect(scroll.offset, 0);
    await tester.pumpWidget(const SizedBox());
  });

  Future<void> pumpNote(
      WidgetTester tester, AppState app, Map<String, dynamic> json) async {
    final note = Note.tryParse(json)!;
    await pumpScreen(
      tester,
      Scaffold(
        body: SingleChildScrollView(
          child: NoteCard(
            appState: app,
            item: TimelineItem(
              activityId: 'https://other.test/a/1',
              activityType: 'Create',
              actor: note.attributedTo,
              note: note,
              boostedBy: '',
              inReplyToPreview: null,
              quotePreview: null,
            ),
          ),
        ),
      ),
    );
    await tester.pump(const Duration(milliseconds: 100));
  }

  testWidgets('a double tap likes and never takes a like back', (tester) async {
    await setUpPumpEnv(tester);
    _phone(tester);
    CoreHttp.useTestClient(FakeHttpClient(defaultResponse: FakeHttpResponse()));
    addTearDown(CoreHttp.reset);
    await pumpNote(tester, await _runningApp(), _note('lake', photo: true));

    Future<void> doubleTap() async {
      final at = tester.getCenter(find.byType(InlineMediaTile));
      await tester.tapAt(at);
      await tester.pump(kDoubleTapMinTime);
      await tester.tapAt(at);
      await tester.pump();
      await tester.pump(const Duration(seconds: 1));
      await tester.pump(const Duration(seconds: 1));
    }

    expect(find.byIcon(Icons.favorite_border_rounded), findsOneWidget);
    await doubleTap();
    expect(find.byIcon(Icons.favorite_border_rounded), findsNothing);
    expect(find.byIcon(Icons.favorite_rounded), findsOneWidget);
    await doubleTap();
    expect(find.byIcon(Icons.favorite_rounded), findsOneWidget);
    expect(find.byType(MediaViewerScreen), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('media behind a warning stay hidden until it is opened',
      (tester) async {
    await setUpPumpEnv(tester);
    _phone(tester);
    CoreHttp.useTestClient(FakeHttpClient(defaultResponse: FakeHttpResponse()));
    addTearDown(CoreHttp.reset);
    await pumpNote(tester, await _runningApp(),
        _note('lake', photo: true, sensitive: true));
    expect(_text('Careful'), findsOneWidget);
    expect(find.byType(InlineMediaTile), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('dragging a photo down closes it', (tester) async {
    await setUpPumpEnv(tester);
    _phone(tester);
    CoreHttp.useTestClient(FakeHttpClient(defaultResponse: FakeHttpResponse()));
    addTearDown(CoreHttp.reset);
    await pumpNote(tester, await _runningApp(), _note('lake', photo: true));
    await tester.tap(find.byType(InlineMediaTile));
    await tester.pump(kDoubleTapTimeout);
    await tester.pump(const Duration(milliseconds: 500));
    await tester.pump(const Duration(milliseconds: 500));
    expect(find.byType(MediaViewerScreen), findsOneWidget);
    await tester.drag(find.byType(MediaViewerScreen), const Offset(0, 300));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 500));
    await tester.pump(const Duration(milliseconds: 500));
    expect(find.byType(MediaViewerScreen), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  test('one video at a time: the most visible one', () {
    final a = Object(), b = Object();
    FeedVideoStage.report(a, 0.6);
    expect(FeedVideoStage.current.value, isNull);
    FeedVideoStage.report(a, 0.8);
    expect(FeedVideoStage.current.value, a);
    // It keeps playing until less than half of it is left.
    FeedVideoStage.report(b, 1);
    expect(FeedVideoStage.current.value, a);
    FeedVideoStage.report(a, 0.4);
    expect(FeedVideoStage.current.value, b);
    FeedVideoStage.report(b, 0);
    expect(FeedVideoStage.current.value, isNull);
    FeedVideoStage.report(a, 0);
  });

  testWidgets('the age of a post is short, then a date', (tester) async {
    late BuildContext context;
    await pumpScreen(tester, Builder(builder: (c) {
      context = c;
      return const SizedBox();
    }));
    final now = DateTime(2026, 6, 15, 12);
    String age(Duration ago) =>
        formatTimeShort(context, now.subtract(ago), now: now);
    expect(age(const Duration(seconds: 50)), '1 min');
    expect(age(const Duration(minutes: 6)), '6 min');
    expect(age(const Duration(hours: 5)), '5 h');
    expect(age(const Duration(days: 3)), '3 d');
    expect(age(const Duration(days: 14)), 'Jun 1');
    expect(age(const Duration(days: 365)), 'Jun 15, 2025');
  });

  testWidgets('older posts that arrive late are not counted as new',
      (tester) async {
    await setUpPumpEnv(tester);
    _phone(tester);
    final feed = _Feed()..install();
    await pumpScreen(tester, TimelinesScreen(appState: await _runningApp()));
    await tester.pumpAndSettle();

    _controller(tester).jumpTo(500);
    await tester.pumpAndSettle();
    feed.fresh.add(_post('late', minute: 0));
    await tester.pump(const Duration(seconds: 20));
    await tester.pumpAndSettle();
    expect(find.textContaining('new post'), findsNothing);
    feed.fresh.add(_post('newest', minute: 59));
    await tester.pump(const Duration(seconds: 20));
    await tester.pumpAndSettle();
    expect(find.text('1 new post'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('links have the color of the app', (tester) async {
    await setUpPumpEnv(tester);
    late BuildContext context;
    await pumpScreen(tester, Builder(builder: (c) {
      context = c;
      return const SizedBox();
    }));
    final rgb = Theme.of(context).colorScheme.primary.toARGB32() & 0xFFFFFF;
    final styles = htmlLinkStyles(context);
    expect(styles(dom.Element.tag('p')), isNull);
    expect(styles(dom.Element.tag('a')),
        {'color': '#${rgb.toRadixString(16).padLeft(6, '0')}'});
  });

  testWidgets('a filter that hides every post looks for older ones',
      (tester) async {
    await setUpPumpEnv(tester);
    _phone(tester);
    final cfg = buildTestConfig();
    final me = '${cfg.publicBaseUrl}/users/${cfg.username}';
    Map<String, dynamic> post(String text, {String? mention}) {
      final post = _post(text, minute: 1);
      (post['object'] as Map)['tag'] = [
        if (mention != null) {'type': 'Mention', 'href': mention},
      ];
      return post;
    }

    final client = FakeHttpClient();
    client.handler = (request) async {
      if (request.url.path != '/_fedi3/timeline/unified') {
        return FakeHttpResponse(body: '{"items":[]}');
      }
      // The post that mentions the user is on the eighth page.
      final page = int.parse(request.url.queryParameters['cursor'] ?? '0');
      return FakeHttpResponse(
        body: jsonEncode({
          'items': [
            if (page == 7) post('for me', mention: me),
            for (var i = 0; i < 20; i++)
              post('page$page-$i', mention: 'https://other.example/users/eve'),
          ],
          if (page < 8) 'next': '${page + 1}',
        }),
      );
    };
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    await pumpScreen(tester, TimelinesScreen(appState: await _runningApp()));
    await tester.pumpAndSettle();
    expect(_text('for me'), findsNothing);

    await tester.tap(find.byIcon(Icons.tune_rounded));
    await tester.pumpAndSettle();
    await tester.ensureVisible(find.text('Mentions of you'));
    await tester.tap(find.text('Mentions of you'));
    await tester.pumpAndSettle();
    expect(_text('for me'), findsOneWidget);
    expect(_text('page'), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/l10n/gen/app_localizations.dart';
import 'package:fedi3/services/embedded_page.dart';
import 'package:fedi3/ui/widgets/link_preview_card.dart';
import 'package:fedi3/ui/widgets/youtube_player.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:material_ui/material_ui.dart';

class _Page implements EmbeddedPage {
  _Page(this.events);

  final EmbeddedPageEvents events;
  final scripts = <String>[];
  Uri? address;
  Map<String, String>? headers;
  bool closed = false;
  Object? error;

  @override
  Future<void> open(Uri address, {required Map<String, String> headers}) async {
    if (error case final error?) throw error;
    this.address = address;
    this.headers = headers;
  }

  @override
  Future<void> run(String script) async => scripts.add(script);
  @override
  Widget view() => const Text('page');
  @override
  Future<void> dispose() async => closed = true;
}

void main() {
  late List<_Page> pages;
  Object? error;

  setUp(() {
    pages = [];
    error = null;
    EmbeddedPage.debugCreate = (events) {
      final page = _Page(events)..error = error;
      pages.add(page);
      return page;
    };
  });
  tearDown(() => EmbeddedPage.debugCreate = null);

  Widget app(Widget child) => MaterialApp(
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        home: Scaffold(body: SingleChildScrollView(child: child)),
      );

  testWidgets('tells YouTube which app shows the video', (tester) async {
    await tester
        .pumpWidget(app(YouTubePlayer(id: 'abcdefghijk', onFailed: () {})));
    final page = pages.single;
    expect(page.address!.host, 'www.youtube-nocookie.com');
    expect(page.address!.path, '/embed/abcdefghijk');
    expect(page.headers, {'Referer': 'https://org.fedi3.client'});
    expect(page.events.allows(page.address!), isTrue);
    expect(page.events.allows(Uri.parse('https://www.youtube.com/watch?v=abc')),
        isFalse);
    await tester.pumpWidget(app(const SizedBox()));
    expect(page.closed, isTrue);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('is never smaller than YouTube allows', (tester) async {
    await tester.pumpWidget(app(Align(
        child: SizedBox(
            width: 240,
            child: YouTubePlayer(id: 'abcdefghijk', onFailed: () {})))));
    expect(tester.getSize(find.byType(YouTubePlayer)), const Size(240, 200));
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('a video that starts stops the other one', (tester) async {
    await tester.pumpWidget(app(Column(children: [
      YouTubePlayer(id: 'abcdefghijk', onFailed: () {}),
      YouTubePlayer(id: 'bbcdefghijk', onFailed: () {}),
    ])));
    pages[0].events.onMessage('playing');
    pages[1].events.onMessage('playing');
    expect(pages[0].scripts.single, contains('pause()'));
    expect(pages[1].scripts, isEmpty);
    await tester.pump(const Duration(seconds: 1));
  });

  for (final byPage in [true, false]) {
    testWidgets('full screen, left from the ${byPage ? 'page' : 'back button'}',
        (tester) async {
      await tester
          .pumpWidget(app(YouTubePlayer(id: 'abcdefghijk', onFailed: () {})));
      var left = 0;
      final events = pages.single.events;
      events.onFullscreen(null, leave: () => left++);
      await tester.pumpAndSettle();
      // The same page cannot be in two places.
      expect(find.text('page', skipOffstage: false), findsOneWidget);
      expect(find.byType(Scaffold), findsOneWidget);
      if (byPage) {
        events.onFullscreen(null);
      } else {
        await tester.binding.handlePopRoute();
      }
      await tester.pumpAndSettle();
      expect(find.text('page'), findsOneWidget);
      expect(find.byType(YouTubePlayer), findsOneWidget);
      expect(left, byPage ? 0 : 1);
      await tester.pump(const Duration(seconds: 1));
    });
  }

  group('a link in a post', () {
    Future<void> show(WidgetTester tester, String id) async {
      CoreHttp.client = MockClient((request) async => http.Response(
          request.url.path.contains('oembed')
              ? jsonEncode({'title': 'A video', 'provider_name': 'YouTube'})
              : '<html><head><meta property="og:title" content="A video">'
                  '</head></html>',
          200,
          headers: {'content-type': 'text/html'}));
      await tester.pumpWidget(
          app(LinkPreviewCard(url: 'https://www.youtube.com/watch?v=$id')));
      await tester.pumpAndSettle();
      expect(pages, isEmpty);
      await tester.tap(find.byIcon(Icons.play_circle_fill));
      await tester.pump();
      await tester.pump();
    }

    testWidgets('plays inside it', (tester) async {
      await show(tester, 'abcdefghijk');
      expect(find.text('page'), findsOneWidget);
      expect(pages.single.address!.path, endsWith('abcdefghijk'));
      await tester.pump(const Duration(seconds: 1));
    });

    testWidgets('leads to the site when there is no web view', (tester) async {
      error = StateError('no WebView2');
      await show(tester, 'bbcdefghijk');
      await tester.pump(const Duration(seconds: 1));
      expect(find.byType(YouTubePlayer), findsNothing);
      expect(find.byType(TextButton), findsOneWidget);
    });
  });
}

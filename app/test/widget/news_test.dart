/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_api.dart';
import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/news_models.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/state/news_store.dart';
import 'package:fedi3/ui/screens/compose_screen.dart';
import 'package:fedi3/ui/screens/news_screen.dart';
import 'package:fedi3/ui/screens/news_sources_screen.dart';
import 'package:fedi3/ui/screens/timelines_screen.dart';
import 'package:fedi3/ui/shell.dart';
import 'package:fedi3/ui/widgets/feed_tabs_bar.dart';
import 'package:fedi3/ui/widgets/news/news_feed_view.dart';
import 'package:fedi3/ui/widgets/news/news_reader.dart';
import 'package:file_selector_platform_interface/file_selector_platform_interface.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

const _blog = 'https://blog.test/feed.xml';
const _paper = 'https://paper.test/rss';

/// The part of the core that keeps the news, as the app sees it.
class _News {
  final feeds = <String, Map<String, dynamic>>{};
  final items = <Map<String, dynamic>>[];
  final refreshes = <bool>[];
  final readAll = <Map<String, dynamic>>[];
  final imported = <String>[];
  String? addError;

  /// What the stream of the core says at every connection.
  String event = '';

  void follow(String url, String title, {String folder = ''}) => feeds[url] = {
        'url': url,
        'title': title,
        'site_url': url,
        'folder': folder,
        'icon_url': '',
        'error': '',
      };

  void publish(String id, String feed, String title,
          {String summary = '', String? html, int hour = 1}) =>
      items.add({
        'id': id,
        'feed_url': feed,
        'feed_title': feeds[feed]!['title'],
        'title': title,
        'link': 'https://site.test/$id',
        'author': 'Ada',
        'summary': summary,
        'image_url': '',
        'published_ms': DateTime.utc(2026, 12, 20, hour).millisecondsSinceEpoch,
        'read': false,
        'saved': false,
        'content_html': html ?? '<p>$summary</p>',
      });

  Map<String, dynamic> item(String id) =>
      items.firstWhere((item) => item['id'] == id);

  FakeHttpResponse call(http.BaseRequest request) {
    final path = request.url.path;
    final query = request.url.queryParameters;
    final body = request is http.Request && request.body.isNotEmpty
        ? jsonDecode(request.body) as Map<String, dynamic>
        : const <String, dynamic>{};
    Object? answer = const <String, dynamic>{'ok': true};
    switch ((request.method, path)) {
      case ('GET', '/_fedi3/stream'):
        return FakeHttpResponse(
            body: event, headers: const {'content-type': 'text/event-stream'});
      case ('GET', '/_fedi3/news'):
        answer = {
          'saved': items.where((i) => i['saved'] == true).length,
          'refreshing': false,
          'feeds': [
            for (final feed in feeds.values)
              {
                ...feed,
                'unread': items
                    .where((i) =>
                        i['feed_url'] == feed['url'] && i['read'] == false)
                    .length,
              }
          ],
        };
      case ('GET', '/_fedi3/news/items'):
        final list = items
            .where(
                (i) => query['feed'] == null || i['feed_url'] == query['feed'])
            .where((i) =>
                query['folder'] == null ||
                feeds[i['feed_url']]?['folder'] == query['folder'])
            .where((i) => query['filter'] != 'unread' || i['read'] == false)
            .where((i) => query['filter'] != 'saved' || i['saved'] == true)
            .map((i) => {...i}..remove('content_html'))
            .toList()
          ..sort((a, b) =>
              (b['published_ms'] as int).compareTo(a['published_ms'] as int));
        answer = {'items': list, 'next': null};
      case ('GET', '/_fedi3/news/item'):
        answer = item(query['id']!);
      case ('POST', '/_fedi3/news/marks'):
        final target = item(body['id'] as String);
        if (body['read'] != null) target['read'] = body['read'];
        if (body['saved'] != null) target['saved'] = body['saved'];
      case ('POST', '/_fedi3/news/read'):
        readAll.add(body);
        for (final i in items) {
          if (body['feed'] == null || i['feed_url'] == body['feed']) {
            i['read'] = true;
          }
        }
      case ('POST', '/_fedi3/news/refresh'):
        refreshes.add(body['force'] == true);
        // Downloads what this device never read.
        final fresh = feeds.values.where((f) => f['checked_at_ms'] == 0);
        answer = {'ok': true, 'started': fresh.isNotEmpty};
        for (final feed in fresh.toList()) {
          feed['checked_at_ms'] = 1;
          publish('synced', feed['url'] as String, 'From the other device',
              hour: 9);
          event = 'data: {"kind":"news","ts_ms":2}\n\n';
        }
      case ('POST', '/_fedi3/news/import'):
        imported.add(body['opml'] as String);
        answer = {'ok': true, 'added': 200, 'skipped': 3};
      case ('POST', '/_fedi3/news/feeds/add'):
        if (addError != null) {
          return FakeHttpResponse(
              statusCode: 400, body: jsonEncode({'error': addError}));
        }
        follow(_paper, 'The Paper');
        answer = {'ok': true, 'url': _paper};
      case ('POST', '/_fedi3/news/feeds'):
        final url = body['url'] as String;
        if (body['delete'] == true) {
          feeds.remove(url);
          items.removeWhere((i) => i['feed_url'] == url && i['saved'] != true);
        } else {
          if (body['title'] != null) feeds[url]!['title'] = body['title'];
          if (body['folder'] != null) feeds[url]!['folder'] = body['folder'];
        }
      case ('GET', '/_fedi3/timeline/unified'):
        answer = {'items': <dynamic>[]};
    }
    return FakeHttpResponse(body: jsonEncode(answer));
  }
}

Future<(AppState, _News)> _start(WidgetTester tester,
    {bool running = true}) async {
  await setUpPumpEnv(tester);
  final news = _News()
    ..follow(_blog, 'Hill Blog')
    ..publish('old', _blog, 'Walking in the fog',
        summary: 'A short note.', hour: 1)
    ..publish('new', _blog, 'First snow on the ridge',
        summary: 'Bring gloves.',
        html: '<h2>First snow on the ridge</h2><p>3 min read</p>'
            '<p>${List.filled(150, 'snow').join(' ')}</p>'
            '<script>alert(1)</script><blockquote>Bring gloves.</blockquote>',
        hour: 5);
  CoreHttp.useTestClient(FakeHttpClient()..handler = news.call);
  addTearDown(CoreHttp.reset);
  NewsStore.instance.clear();
  addTearDown(NewsStore.instance.clear);
  final app =
      buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
  if (running) await app.startCore();
  return (app, news);
}

/// The section with the panel that the shell puts beside it.
Widget _desktop(AppState app) => Row(
      children: [
        Expanded(child: NewsScreen(appState: app)),
        SizedBox(
            width: 320, child: Material(child: NewsSidebar(appState: app))),
      ],
    );

/// A file picker that gives a list written in Latin-1.
class _Picker extends FileSelectorPlatform {
  _Picker(this.onOpen);

  final Future<void> Function() onOpen;

  @override
  Future<XFile?> openFile(
      {List<XTypeGroup>? acceptedTypeGroups,
      String? initialDirectory,
      String? confirmButtonText}) async {
    await onOpen();
    return XFile.fromData(latin1.encode(
        '<?xml version="1.0" encoding="ISO-8859-1"?><opml>Novità</opml>'));
  }
}

void _wide(WidgetTester tester) {
  tester.view.physicalSize = const Size(1400, 900);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
}

List<String> _titles(WidgetTester tester) => [
      for (final card
          in tester.widgetList<NewsArticleCard>(find.byType(NewsArticleCard)))
        card.article.title,
    ];

void main() {
  test('an article says how long it takes to read', () {
    NewsArticle article(String? html, String summary) => NewsArticle(
        id: 'a',
        feedUrl: _blog,
        feedTitle: 'Blog',
        title: 'T',
        summary: summary,
        contentHtml: html);
    expect(article(null, 'A few words').readingMinutes, 0);
    expect(
        article('<p>${List.filled(500, 'w').join(' ')}</p>', '').readingMinutes,
        3);
    expect(NewsArticle.tryParse({'title': 'No id'}), isNull);
    expect(
        NewsFeed.tryParse({'url': _blog, 'title': 'Blog', 'unread': 3})?.unread,
        3);
  });

  testWidgets('the news list the articles of the feeds, the latest first',
      (tester) async {
    _wide(tester);
    final (app, news) = await _start(tester);
    await pumpScreen(tester, _desktop(app));
    await tester.pumpAndSettle();
    expect(_titles(tester), ['First snow on the ridge', 'Walking in the fog']);
    // Opening the section asks for what the sites published meanwhile, once.
    expect(news.refreshes, [false]);
    expect(NewsStore.instance.unread, 2);

    // Saved here, kept by the core for the other devices.
    await tester.tap(find.byTooltip('Save').first);
    await tester.pumpAndSettle();
    expect(news.item('new')['saved'], isTrue);
    await tester.tap(find.text('Saved'));
    await tester.pumpAndSettle();
    expect(_titles(tester), ['First snow on the ridge']);

    await tester.tap(find.text('To read'));
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Mark all these as read'));
    await tester.pumpAndSettle();
    expect(news.readAll, hasLength(1));
    expect(find.text('You have read everything'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('beside the list the panel has the feeds, folders and filters',
      (tester) async {
    _wide(tester);
    final (app, news) = await _start(tester);
    news
      ..follow(_paper, 'The Paper', folder: 'Papers')
      ..publish('p1', _paper, 'Paper one', hour: 3)
      ..publish('p2', _paper, 'Paper two', hour: 2);
    news.item('p2')['read'] = true;
    await pumpScreen(tester, _desktop(app));
    await tester.pumpAndSettle();
    expect(find.byType(NewsSourcesBar), findsNothing);
    expect(find.byType(NewsFilterBar), findsNothing);
    expect(_titles(tester), hasLength(4));

    await tester.tap(find.text('Papers'));
    await tester.pumpAndSettle();
    expect(_titles(tester), ['Paper one', 'Paper two']);
    // What is to be read, inside the folder and then in one feed.
    await tester.tap(find.text('To read'));
    await tester.pumpAndSettle();
    expect(_titles(tester), ['Paper one']);
    await tester.tap(find.byKey(const ValueKey(_blog)));
    await tester.pumpAndSettle();
    expect(_titles(tester), ['First snow on the ridge', 'Walking in the fog']);
    await tester.tap(find.byTooltip('Mark all these as read'));
    await tester.pumpAndSettle();
    expect(news.readAll.single, {'feed': _blog});
    await tester.tap(find.text('All'));
    await tester.pumpAndSettle();
    expect(_titles(tester), hasLength(4));
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a window without the panel keeps the rows above the list',
      (tester) async {
    _wide(tester);
    tester.view.physicalSize = const Size(1100, 900);
    final (app, _) = await _start(tester);
    await pumpScreen(tester, NewsScreen(appState: app));
    await tester.pumpAndSettle();
    expect(find.byType(NewsSourcesBar), findsOneWidget);
    expect(find.byType(NewsFilterBar), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a button brings the news back to the top', (tester) async {
    _wide(tester);
    final (app, news) = await _start(tester);
    for (var i = 0; i < 20; i++) {
      news.publish('more$i', _blog, 'More $i', summary: 'Text', hour: 0);
    }
    await pumpScreen(tester, _desktop(app));
    await tester.pumpAndSettle();
    final button = find.byTooltip('Back to top');
    expect(button.hitTestable(), findsNothing);
    await tester.drag(find.byType(NewsFeedView), const Offset(0, -1500));
    await tester.pumpAndSettle();
    expect(find.text('First snow on the ridge').hitTestable(), findsNothing);
    await tester.tap(button);
    await tester.pumpAndSettle();
    expect(find.text('First snow on the ridge').hitTestable(), findsOneWidget);
    expect(button.hitTestable(), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a list is imported also when the core stopped behind the picker',
      (tester) async {
    final (app, news) = await _start(tester);
    final before = FileSelectorPlatform.instance;
    addTearDown(() => FileSelectorPlatform.instance = before);
    FileSelectorPlatform.instance = _Picker(() => app.stopCore());
    await pumpScreen(tester, NewsSourcesScreen(appState: app));
    await tester.pumpAndSettle();
    await tester.scrollUntilVisible(
        find.text('Import from another reader'), 200,
        scrollable: find.byType(Scrollable).first);
    await tester.tap(find.text('Import from another reader'));
    await tester.pump();
    await tester
        .runAsync(() => Future<void>.delayed(const Duration(milliseconds: 50)));
    await tester.pump(const Duration(seconds: 2));
    expect(news.imported, isEmpty);

    await app.startCore();
    for (var i = 0; i < 10; i++) {
      await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 5)));
      await tester.pump(const Duration(milliseconds: 300));
    }
    expect(news.imported.single, endsWith('<opml>Novità</opml>'));
    expect(
        find.text('200 sources added. 3 sources were left out: '
            'you can follow up to 200.'),
        findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('the section built before the core starts fills once it is on',
      (tester) async {
    _wide(tester);
    final (app, _) = await _start(tester, running: false);
    await pumpScreen(tester, NewsScreen(appState: app));
    await tester.pumpAndSettle();
    expect(find.textContaining('not connected'), findsOneWidget);
    expect(find.byType(NewsArticleCard), findsNothing);

    await app.startCore();
    await tester.pumpAndSettle();
    expect(find.textContaining('not connected'), findsNothing);
    expect(_titles(tester), ['First snow on the ridge', 'Walking in the fog']);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('an article opens in place, clean, and counts as read',
      (tester) async {
    _wide(tester);
    final (app, news) = await _start(tester);
    await pumpScreen(tester, NewsScreen(appState: app));
    await tester.pumpAndSettle();
    await tester.tap(find.text('First snow on the ridge'));
    await tester.pumpAndSettle();
    expect(news.item('new')['read'], isTrue);
    expect(find.byType(NewsReader), findsOneWidget);
    // The title is shown once, the script and the reading time not at all.
    expect(find.text('First snow on the ridge'), findsOneWidget);
    expect(find.textContaining('min read', findRichText: true), findsOneWidget);
    expect(find.textContaining('alert', findRichText: true), findsNothing);
    expect(find.textContaining('Bring gloves.', findRichText: true),
        findsOneWidget);
    expect(find.text('By Ada'), findsOneWidget);

    // A post about it starts from its title and address.
    await tester.tap(find.text('Post on Fedi3'));
    await tester.pumpAndSettle();
    final composer = tester.widget<ComposeScreen>(find.byType(ComposeScreen));
    expect(composer.initialText,
        'First snow on the ridge\n\nhttps://site.test/new');
    tester.state<NavigatorState>(find.byType(Navigator)).pop();
    await tester.pumpAndSettle();

    await tester.tap(find.byTooltip('Back'));
    await tester.pumpAndSettle();
    expect(find.byType(NewsReader), findsNothing);
    expect(_titles(tester), hasLength(2));
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a feed is followed by the address of its site, then removed',
      (tester) async {
    final (app, news) = await _start(tester);
    await pumpScreen(tester, NewsSourcesScreen(appState: app));
    await tester.pumpAndSettle();
    expect(find.text('Hill Blog'), findsOneWidget);
    expect(find.textContaining('2 to read'), findsOneWidget);

    news.addError = 'no_feed';
    await tester.enterText(find.byType(TextField), 'paper.test');
    await tester.tap(find.text('Add'));
    await tester.pumpAndSettle();
    expect(find.textContaining('No feed found'), findsOneWidget);

    news.addError = null;
    await tester.tap(find.text('Add'));
    await tester.pumpAndSettle();
    expect(find.text('You now follow The Paper.'), findsOneWidget);
    expect(find.text('The Paper'), findsOneWidget);

    await tester.tap(find.byTooltip('More actions').last);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Move to a folder'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(TextField).last, 'Papers');
    await tester.pump();
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();
    expect(news.feeds[_paper]!['folder'], 'Papers');
    expect(find.text('Papers'), findsOneWidget);

    await tester.ensureVisible(find.byTooltip('More actions').last);
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('More actions').last);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Stop following'));
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(FilledButton, 'Stop following'));
    await tester.pumpAndSettle();
    expect(news.feeds.keys, [_blog]);
    expect(find.text('The Paper'), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('on a phone the news are a tab of the Home', (tester) async {
    final (app, _) = await _start(tester);
    await NewsStore.instance.load(CoreApi(config: app.config!));
    await pumpScreen(tester, TimelinesScreen(appState: app));
    await tester.pumpAndSettle();
    final tab = find.descendant(
        of: find.byType(FeedTabsBar), matching: find.text('News'));
    // What is to be read is counted on the tab.
    expect(
        find.descendant(of: find.byType(FeedTabsBar), matching: find.text('2')),
        findsOneWidget);
    await tester.tap(tab);
    await tester.pumpAndSettle();
    expect(_titles(tester), ['First snow on the ridge', 'Walking in the fog']);

    // An article is a page of its own here.
    await tester.tap(find.text('Walking in the fog'));
    await tester.pumpAndSettle();
    expect(find.byType(NewsReader), findsOneWidget);
    expect(find.textContaining('only the beginning'), findsOneWidget);
    await tester.pageBack();
    await tester.pumpAndSettle();
    expect(find.byType(NewsArticleCard), findsNWidgets(2));
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a feed added on another device is downloaded when it arrives',
      (tester) async {
    _wide(tester);
    final (app, news) = await _start(tester);
    await pumpScreen(tester, Shell(appState: app));
    await tester.pump(const Duration(seconds: 1));
    final before = news.refreshes.length;
    expect(NewsStore.instance.feeds, hasLength(1));

    news.follow(_paper, 'The Paper');
    news.feeds[_paper]!['checked_at_ms'] = 0;
    news.event = 'data: {"kind":"account","ts_ms":1}\n\n';
    for (var i = 0; i < 40; i++) {
      await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 5)));
      await tester.pump(const Duration(milliseconds: 500));
    }
    // Once, and not again when the core says that it is done.
    expect(news.refreshes.skip(before), [false]);
    expect(NewsStore.instance.hasNewFeeds, isFalse);
    expect(NewsStore.instance.feed(_paper)!.unread, 1);
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 3));
  });

  testWidgets('a feed that cannot be downloaded is not asked without end',
      (tester) async {
    final (app, news) = await _start(tester);
    final api = CoreApi(config: app.config!);
    final store = NewsStore.instance;
    news.follow(_paper, 'The Paper');
    news.feeds[_paper]!['checked_at_ms'] = 0;
    await store.load(api);
    expect(store.hasNewFeeds, isTrue);
    await store.refresh(api);
    // The core did not manage to note that it tried.
    news.feeds[_paper]!['checked_at_ms'] = 0;
    await store.changed(api);
    expect(store.hasNewFeeds, isFalse);
    await store.refresh(api);
    expect(news.refreshes, [false]);
  });
}

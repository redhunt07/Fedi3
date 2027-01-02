/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/note_models.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/ui/screens/compose_screen.dart';
import 'package:fedi3/ui/screens/media_viewer_screen.dart';
import 'package:fedi3/ui/widgets/mention_pill.dart';
import 'package:fedi3/ui/widgets/note_card.dart';
import 'package:fedi3/ui/widgets/reply_composer.dart';
import 'package:fedi3/ui/widgets/status_avatar.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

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

TimelineItem _item({String content = '<p>hello world</p>'}) {
  final note = Note.tryParse({
    'id': 'https://other.test/notes/1',
    'type': 'Note',
    'attributedTo': 'https://other.test/users/bob',
    'content': content,
    'published': '2026-10-31T10:00:00Z',
  })!;
  return TimelineItem(
    activityId: 'https://other.test/activities/1',
    activityType: 'Create',
    actor: 'https://other.test/users/bob',
    note: note,
    boostedBy: '',
    inReplyToPreview: null,
    quotePreview: null,
  );
}

void main() {
  testWidgets('a mention stays in its sentence', (tester) async {
    await setUpPumpEnv(tester);
    CoreHttp.useTestClient(
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}')));
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(
        tester,
        Scaffold(
            body: SingleChildScrollView(
                child: NoteCard(
                    appState: app,
                    item: _item(
                        content: '<p>Ciao <a class="u-url mention" '
                            'href="https://other.test/users/eve">@eve</a> '
                            'come va</p>')))));
    await tester.pumpAndSettle();
    final pill = tester.getRect(find.byType(MentionPill));
    final line =
        tester.getRect(find.textContaining('Ciao', findRichText: true));
    // On the line of the words around it, not in a block of its own.
    expect(line.height, lessThan(40));
    expect(pill.center.dy, closeTo(line.center.dy, 6));
    expect(pill.left, greaterThan(line.left + 20));
  });

  testWidgets('a normal note opens external links through the URL policy',
      (tester) async {
    await setUpPumpEnv(tester);
    CoreHttp.useTestClient(
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}')));
    addTearDown(CoreHttp.reset);
    final opened = <String>[];
    final messenger =
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    const linuxLaunch = BasicMessageChannel<Object?>(
        'dev.flutter.pigeon.url_launcher_linux.UrlLauncherApi.launchUrl',
        StandardMessageCodec());
    messenger.setMockDecodedMessageHandler(linuxLaunch, (message) async {
      if (message is List && message.first is String) {
        opened.add(message.first as String);
      }
      return <Object?>[null];
    });
    addTearDown(
        () => messenger.setMockDecodedMessageHandler(linuxLaunch, null));
    for (final channel in [
      'plugins.flutter.io/url_launcher',
      'plugins.flutter.io/url_launcher_linux'
    ]) {
      messenger.setMockMethodCallHandler(MethodChannel(channel), (call) async {
        if (call.arguments is Map) {
          final url = (call.arguments as Map)['url'];
          if (url is String) opened.add(url);
        }
        return true;
      });
      addTearDown(() =>
          messenger.setMockMethodCallHandler(MethodChannel(channel), null));
    }
    final app = await _runningApp();
    await pumpScreen(
        tester,
        NoteCard(
            appState: app,
            item: _item(
                content:
                    '<p><a href="https://external.example/article">External link</a></p>')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    for (var attempt = 0;
        attempt < 50 &&
            find.text('External link', findRichText: true).evaluate().isEmpty;
        attempt++) {
      await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pump();
    }
    await tester.tapAt(
        tester.getTopLeft(find.text('External link', findRichText: true)) +
            const Offset(12, 8));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(opened, contains('https://external.example/article'));
  });
  testWidgets('a card reused for another post shows its author',
      (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    TimelineItem by(String name) => TimelineItem.tryFromActivity({
          'id': 'https://reuse.test/activities/$name',
          'type': 'Create',
          'actor': 'https://reuse.test/users/$name',
          'object': {
            'id': 'https://reuse.test/notes/$name',
            'type': 'Note',
            'attributedTo': 'https://reuse.test/users/$name',
            'content': '<p>post of $name</p>',
          },
        })!;
    client.handler = (request) {
      final name = ['ann', 'carl'].firstWhere(
          (n) => Uri.decodeFull('${request.url}').contains('users/$n'),
          orElse: () => '');
      return FakeHttpResponse(
          body: name.isEmpty
              ? '{}'
              : jsonEncode({
                  'id': 'https://reuse.test/users/$name',
                  'type': 'Person',
                  'preferredUsername': name,
                  'name': 'Name of $name',
                }));
    };
    for (final name in ['ann', 'carl']) {
      await pumpScreen(tester, NoteCard(appState: app, item: by(name)));
      for (var i = 0; i < 5; i++) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(find.text('Name of $name'), findsOneWidget);
    }
  });

  testWidgets('a media-only post is not shown as unsupported', (tester) async {
    await setUpPumpEnv(tester);
    CoreHttp.useTestClient(FakeHttpClient(defaultResponse: FakeHttpResponse()));
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    final note = Note.tryParse({
      'id': 'https://other.test/notes/2',
      'type': 'Note',
      'attributedTo': 'https://other.test/users/bob',
      'content': '',
      'published': '2026-10-31T10:00:00Z',
      'attachment': [
        {
          'type': 'Document',
          'mediaType': 'image/jpeg',
          'url': 'https://other.test/media/1.jpg',
        }
      ],
    })!;
    expect(note.attachments, isNotEmpty);
    final item = TimelineItem(
      activityId: 'https://other.test/activities/2',
      activityType: 'Create',
      actor: 'https://other.test/users/bob',
      note: note,
      boostedBy: '',
      inReplyToPreview: null,
      quotePreview: null,
    );
    await pumpScreen(
        tester, NoteCard(appState: app, item: item, showRawFallback: true));
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.text('Unsupported item'), findsNothing);
  });

  testWidgets('timeline reply exposes the media attachment composer',
      (tester) async {
    await setUpPumpEnv(tester);
    CoreHttp.useTestClient(FakeHttpClient(defaultResponse: FakeHttpResponse()));
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, NoteCard(appState: app, item: _item()));
    await tester.pump(const Duration(milliseconds: 100));
    await tester.tap(find.byIcon(Icons.mode_comment_outlined));
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.byType(ReplyComposer), findsOneWidget);
    expect(find.byTooltip('Attach media'), findsOneWidget);
  });

  testWidgets('AW-08 note card like triggers the correct outbox call',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient(
      defaultResponse: FakeHttpResponse(body: '{}'),
    );
    client.json('GET', '/_fedi3/reactions/me', {'items': <dynamic>[]});
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app = await _runningApp();
    await pumpScreen(tester, NoteCard(appState: app, item: _item()));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 50));

    expect(find.byType(NoteCard), findsOneWidget);

    await tester.tap(find.byIcon(Icons.favorite_border_rounded));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 50));

    final outbox = client.requestsFor('POST', '/users/alice/outbox');
    expect(outbox, hasLength(1));
    final likeIndex =
        client.requests.indexWhere((r) => r.url.path == '/users/alice/outbox');
    final payload =
        jsonDecode(client.requestBodies[likeIndex]) as Map<String, dynamic>;
    expect(payload['type'], 'Like');
    expect(payload['object'], 'https://other.test/notes/1');
    expect(payload['to'], ['https://other.test/users/bob']);
    expect(payload['actor'], 'https://example.test/users/alice');
  });

  testWidgets('AW-08b note card boost sends an Announce', (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    client.json('GET', '/_fedi3/reactions/me', {'items': <dynamic>[]});
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app = await _runningApp();
    await pumpScreen(tester, NoteCard(appState: app, item: _item()));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 50));

    await tester.tap(find.byIcon(Icons.repeat_rounded));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 50));

    final announceIndex =
        client.requests.indexWhere((r) => r.url.path == '/users/alice/outbox');
    final payload =
        jsonDecode(client.requestBodies[announceIndex]) as Map<String, dynamic>;
    expect(payload['type'], 'Announce');
    expect(payload['object'], 'https://other.test/notes/1');
  });

  for (final media in ['kept', 'removed']) {
    testWidgets(
        'a post is edited on the page that writes new ones, media $media',
        (tester) async {
      await setUpPumpEnv(tester);
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(900, 1400);
      addTearDown(tester.view.reset);
      final app = await _runningApp();
      final cfg = app.config!;
      final me = '${cfg.publicBaseUrl}/users/${cfg.username}';
      final post = {
        'id': '$me/objects/1',
        'type': 'Note',
        'attributedTo': me,
        'content': '<p>hello <strong>world</strong></p>',
        'summary': 'careful',
        'sensitive': true,
        'published': '2026-10-31T10:00:00Z',
        'to': ['$me/followers'],
        'attachment': [
          for (final name in ['one', 'two'])
            {
              'type': 'Document',
              'mediaType': 'application/pdf',
              'url': 'https://a.test/$name.pdf',
              'name': 'About $name',
            },
        ],
      };
      final client = FakeHttpClient();
      client.handler = (request) => FakeHttpResponse(
          body: request.url.path == '/_fedi3/object' ? jsonEncode(post) : '{}');
      CoreHttp.useTestClient(client);
      addTearDown(CoreHttp.reset);
      final item = TimelineItem(
        activityId: '$me/activities/1',
        activityType: 'Create',
        actor: me,
        note: Note.tryParse(post)!,
        boostedBy: '',
        inReplyToPreview: null,
        quotePreview: null,
      );
      await pumpScreen(tester,
          SingleChildScrollView(child: NoteCard(appState: app, item: item)));
      await tester.pump(const Duration(milliseconds: 100));
      await tester.tap(find.byIcon(Icons.more_horiz_rounded));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Edit'));
      await tester.pumpAndSettle();

      expect(find.byType(ComposeScreen), findsOneWidget);
      expect(find.text('Edit post'), findsOneWidget);
      expect(find.text('Followers only'), findsOneWidget);
      final text = find.byWidgetPredicate(
          (w) => w is TextField && w.controller?.text == 'hello **world**');
      expect(text, findsOneWidget);

      await tester.enterText(text, 'hello *again*');
      await tester.tap(find.widgetWithText(FilterChip, 'Content warning'));
      await tester.pump();
      if (media == 'kept') {
        await tester.tap(find.widgetWithText(FilterChip, 'Sensitive media'));
        await tester.pump();
      }
      await tester.tap(find.byTooltip('Remove attachment').first);
      await tester.pump();
      if (media == 'removed') {
        // Nothing is left that could be sensitive.
        await tester.tap(find.byTooltip('Remove attachment'));
        await tester.pump();
        expect(
            find.widgetWithText(FilterChip, 'Sensitive media'), findsNothing);
      }
      // Leaving asks before it loses the changes.
      await tester.tap(find.byType(CloseButton));
      await tester.pumpAndSettle();
      expect(find.text('Discard the changes?'), findsOneWidget);
      await tester.tap(find.text('Keep editing'));
      await tester.pumpAndSettle();

      await tester.tap(find.widgetWithText(FilledButton, 'Save'));
      await tester.pumpAndSettle();
      expect(find.byType(ComposeScreen), findsNothing);
      final sent = [
        for (final body in client.requestBodies)
          if (body.contains('"Update"')) jsonDecode(body) as Map
      ].single;
      expect(sent['to'], ['$me/followers']);
      final object = sent['object'] as Map;
      expect(object['id'], '$me/objects/1');
      expect(object['content'], '<p>hello <em>again</em></p>');
      expect(object['summary'], '');
      expect(object['sensitive'], isFalse);
      expect(object['attachment'],
          [if (media == 'kept') (post['attachment'] as List).last]);
    });
  }

  testWidgets('AW-14 avatar exposes a semantic label', (tester) async {
    await setUpPumpEnv(tester);
    CoreHttp.useTestClient(
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}')));
    addTearDown(CoreHttp.reset);

    await pumpScreen(
      tester,
      const Scaffold(
        body: StatusAvatar(
          imageUrl: 'http://127.0.0.1:8788/media/avatar.png',
          size: 40,
        ),
      ),
    );
    await tester.pump();

    final image = tester.widget<Image>(find.byType(Image));
    expect(image.semanticLabel, 'Avatar');
  });

  test('a description that only repeats the file name is not a caption', () {
    String? caption(String name) => NoteAttachment.parseList([
          {'url': 'https://other.test/1', 'name': name}
        ]).single.caption;
    expect(caption('IMG 2024.JPG'), isNull);
    expect(caption('  '), isNull);
    expect(caption('Sunrise. The lake is calm.'), 'Sunrise. The lake is calm.');
  });

  testWidgets('captions are shown with one media and with several',
      (tester) async {
    await setUpPumpEnv(tester);
    CoreHttp.useTestClient(FakeHttpClient(defaultResponse: FakeHttpResponse()));
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    for (final names in [
      ['Sunrise on the lake'],
      ['Sunrise on the lake', 'The old mill', 'photo.jpg'],
    ]) {
      final note = Note.tryParse({
        'type': 'Note',
        'id': 'https://other.test/notes/${names.length}',
        'attributedTo': 'https://other.test/users/bob',
        'content': '<p>Trip</p>',
        'attachment': [
          for (final (i, name) in names.indexed)
            {
              'type': 'Document',
              'mediaType': 'image/jpeg',
              'url': 'https://other.test/media/$i.jpg',
              'name': name,
            }
        ],
      })!;
      final item = TimelineItem(
        activityId: 'https://other.test/activities/${names.length}',
        activityType: 'Create',
        actor: 'https://other.test/users/bob',
        note: note,
        boostedBy: '',
        inReplyToPreview: null,
        quotePreview: null,
      );
      await pumpScreen(
          tester,
          SingleChildScrollView(
              key: ValueKey(names.length),
              child: NoteCard(appState: app, item: item)));
      await tester.pump(const Duration(milliseconds: 100));
      for (final name in names) {
        expect(find.text(name),
            name == 'photo.jpg' ? findsNothing : findsOneWidget);
      }
    }
    await tester.ensureVisible(find.text('The old mill'));
    // The label lets the tap through to the photo; the viewer shows the text.
    await tester.tapAt(tester.getCenter(find.text('The old mill')));
    // A second tap could still make it a like.
    await tester.pump(kDoubleTapTimeout);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 500));
    expect(
        find.descendant(
            of: find.byType(MediaViewerScreen),
            matching: find.text('The old mill')),
        findsOneWidget);
    // Readable on the black bar in the light theme too.
    expect(IconTheme.of(tester.element(find.byIcon(Icons.download))).color,
        Colors.white);
  });

  testWidgets('a custom emoji in the name of who boosted is drawn',
      (tester) async {
    await setUpPumpEnv(tester);
    const booster = 'https://other.test/users/emoji-fan';
    CoreHttp.useTestClient(FakeHttpClient()
      ..handler = (request) => FakeHttpResponse(
          body: request.url.toString().contains('emoji-fan')
              ? jsonEncode({
                  'id': booster,
                  'type': 'Person',
                  'name': 'Ada :fox:',
                  'tag': [
                    {
                      'type': 'Emoji',
                      'name': ':fox:',
                      'icon': {'url': 'https://other.test/fox.png'},
                    }
                  ],
                })
              : '{}'));
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    final item = _item();
    await pumpScreen(
        tester,
        SingleChildScrollView(
            child: NoteCard(
                appState: app,
                item: TimelineItem(
                  activityId: item.activityId,
                  activityType: 'Announce',
                  actor: booster,
                  note: item.note,
                  boostedBy: booster,
                  inReplyToPreview: null,
                  quotePreview: null,
                ))));
    await tester.pump(const Duration(milliseconds: 100));
    final line = find.textContaining('Ada', findRichText: true);
    expect(line, findsOneWidget);
    final image = tester
        .widget<Image>(find.descendant(of: line, matching: find.byType(Image)));
    final picture = (image.image as ResizeImage).imageProvider;
    expect((picture as NetworkImage).url, 'https://other.test/fox.png');
    await tester.pumpWidget(const SizedBox());
  });
}

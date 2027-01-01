/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/model/ui_prefs.dart';
import 'package:fedi3/model/note_models.dart';
import 'package:fedi3/ui/screens/note_detail_screen.dart';
import 'package:fedi3/ui/screens/notifications_screen.dart';
import 'package:fedi3/ui/screens/profile_screen.dart';
import 'package:fedi3/ui/widgets/status_avatar.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;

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

Map<String, dynamic> _follow(String actor) => {
      'ts': 1760000000000,
      'activity': {'type': 'Follow', 'actor': actor},
    };

Map<String, dynamic> _like(String actor, String noteId) => {
      'ts': 1760000000000,
      'activity': {
        'type': 'Like',
        'actor': actor,
        'object': {'id': noteId, 'content': 'post $noteId'},
      },
    };

void main() {
  testWidgets('grouped by day, the photo of a post behind a warning is hidden',
      (tester) async {
    await setUpPumpEnv(tester);
    final now = DateTime.now();
    Map<String, dynamic> like(String who, int days, {bool sensitive = false}) =>
        {
          'ts': DateTime(now.year, now.month, now.day - days)
              .millisecondsSinceEpoch,
          'activity': {
            'type': 'Like',
            'actor': 'https://days.test/users/$who',
            'object': {
              'id': 'https://days.test/notes/$who',
              'content': 'post $who',
              'sensitive': sensitive,
              'attachment': [
                {
                  'type': 'Document',
                  'mediaType': 'image/png',
                  'url': 'https://days.test/$who.png',
                },
              ],
            },
          },
        };
    final client = FakeHttpClient();
    client.handler = (request) => FakeHttpResponse(
        body: request.url.path == '/_fedi3/notifications'
            ? jsonEncode({
                'items': [
                  like('a', 0),
                  like('b', 1, sensitive: true),
                  like('c', 3),
                  like('d', 40),
                ],
              })
            : (request.url.path == '/_fedi3/stream' ? '' : '{}'));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, NotificationsScreen(appState: app));
    await tester.pumpAndSettle();
    for (final day in ['Today', 'Yesterday', 'This week', 'Earlier']) {
      expect(find.text(day), findsOneWidget, reason: day);
    }
    Finder photo(String who) => find.byWidgetPredicate((w) {
          if (w is! Image) return false;
          final image = w.image;
          final source = image is ResizeImage ? image.imageProvider : image;
          return source is NetworkImage &&
              source.url == 'https://days.test/$who.png';
        });
    expect(photo('a'), findsOneWidget);
    expect(photo('b'), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('what arrives in a window behind others stays unread until used',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient();
    client.handler = (request) => FakeHttpResponse(
        body: request.url.path == '/_fedi3/notifications'
            ? jsonEncode({
                'items': [_follow('https://behind.test/users/a')],
              })
            : (request.url.path == '/_fedi3/stream' ? '' : '{}'));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    addTearDown(() => tester.binding
        .handleAppLifecycleStateChanged(AppLifecycleState.resumed));
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    final app = await _runningApp();
    await pumpScreen(tester, NotificationsScreen(appState: app));
    await tester.pumpAndSettle();
    expect(app.unreadNotifications, 1);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await tester.pumpAndSettle();
    expect(app.unreadNotifications, 0);
    await tester.pumpWidget(const SizedBox());
  }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

  testWidgets('generic inbox activity does not refresh personal notifications',
      (tester) async {
    await setUpPumpEnv(tester);
    var notificationCalls = 0;
    final client = FakeHttpClient();
    client.handler = (request) {
      if (request.url.path == '/_fedi3/notifications') {
        notificationCalls++;
        return FakeHttpResponse(body: jsonEncode({'items': []}));
      }
      if (request.url.path == '/_fedi3/stream') {
        return FakeHttpResponse(
          headers: const {'content-type': 'text/event-stream'},
          body: 'data: {"kind":"inbox","activity_type":"Like","ts_ms":1}\n\n',
        );
      }
      return FakeHttpResponse(body: '{}');
    };
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, NotificationsScreen(appState: app));
    await tester.pumpAndSettle();
    for (var i = 0; i < 6; i++) {
      await tester.pump(const Duration(milliseconds: 400));
      await tester.pumpAndSettle();
    }
    expect(notificationCalls, 1);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('an empty page is followed by the older personal notifications',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient();
    client.handler = (request) => FakeHttpResponse(
        body: request.url.path == '/_fedi3/notifications'
            ? jsonEncode(request.url.queryParameters.containsKey('cursor')
                ? {
                    'items': [
                      _follow('https://older-notifications.test/users/follower')
                    ]
                  }
                : {'items': [], 'next': 'older-page'})
            : (request.url.path == '/_fedi3/stream' ? '' : '{}'));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, NotificationsScreen(appState: app, active: false));
    await tester.pumpAndSettle();
    expect(find.text('follower'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('the button of a follow says what is left to do', (tester) async {
    await setUpPumpEnv(tester);
    const friend = 'https://follow-back.test/users/friend';
    const stranger = 'https://follow-back.test/users/stranger';
    var asked = 0;
    final client = FakeHttpClient();
    client.handler = (request) {
      final path = request.url.path;
      if (path == '/_fedi3/notifications') {
        return FakeHttpResponse(
            body: jsonEncode({
          'items': [_follow(friend), _follow(stranger)]
        }));
      }
      if (path == '/_fedi3/social/status') {
        final followed = request.url.queryParameters['actor'] == friend;
        return FakeHttpResponse(
            body: jsonEncode({'status': followed ? 'accepted' : 'none'}));
      }
      if (request.method == 'POST') asked++;
      return FakeHttpResponse(body: path == '/_fedi3/stream' ? '' : '{}');
    };
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, NotificationsScreen(appState: app, active: false));
    await tester.pumpAndSettle();
    // Who is already followed gets no button.
    final button = find.byType(FilledButton);
    expect(button, findsOneWidget);

    await tester.tap(button);
    await tester.pumpAndSettle();
    expect(asked, greaterThan(0));
    expect(tester.widget<FilledButton>(button).onPressed, isNull);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a follow made elsewhere takes the button away at the next read',
      (tester) async {
    await setUpPumpEnv(tester);
    const friend = 'https://follow-later.test/users/friend';
    var followed = false;
    final client = FakeHttpClient();
    client.handler = (request) {
      final path = request.url.path;
      if (path == '/_fedi3/notifications') {
        return FakeHttpResponse(
            body: jsonEncode({
          'items': [
            // "Follow accepted" arrives for the same account.
            if (followed)
              {
                'ts': 1760000001000,
                'activity': {'type': 'Accept', 'actor': friend},
              },
            _follow(friend),
          ]
        }));
      }
      if (path == '/_fedi3/social/status') {
        return FakeHttpResponse(
            body: jsonEncode({'status': followed ? 'accepted' : 'none'}));
      }
      return FakeHttpResponse(body: path == '/_fedi3/stream' ? '' : '{}');
    };
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, NotificationsScreen(appState: app, active: false));
    await tester.pumpAndSettle();
    expect(find.byType(FilledButton), findsOneWidget);

    // Followed from the profile; the page reads its list again.
    followed = true;
    await tester.pump(const Duration(seconds: 16));
    await tester.pumpAndSettle();
    expect(find.text('Follow accepted'), findsOneWidget);
    expect(find.byType(FilledButton), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets(
      'prepending a follow keeps displayed identity and profile target together',
      (tester) async {
    await setUpPumpEnv(tester);
    const peppe = 'https://notification-identity.test/users/peppenamir';
    const panormus = 'https://notification-identity.test/users/panormus';
    var items = [_follow(peppe)];
    final client = FakeHttpClient();
    client.handler = (request) {
      if (request.url.path == '/_fedi3/notifications') {
        return FakeHttpResponse(body: jsonEncode({'items': items}));
      }
      if (request.url.host == 'notification-identity.test') {
        final name = request.url.pathSegments.last;
        return FakeHttpResponse(
            body: jsonEncode({
          'type': 'Person',
          'id': request.url.toString(),
          'preferredUsername': name,
          'name': name,
        }));
      }
      return FakeHttpResponse(
          body: request.url.path == '/_fedi3/stream' ? '' : '{}');
    };
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, NotificationsScreen(appState: app, active: false));
    await tester.pumpAndSettle();
    expect(find.text('@peppenamir@notification-identity.test'), findsOneWidget);
    items = [_follow(panormus), ...items];
    await tester.pump(const Duration(seconds: 15));
    await tester.pumpAndSettle();
    final firstCard = find.byType(Card).first;
    expect(find.descendant(of: firstCard, matching: find.text('panormus')),
        findsOneWidget);
    expect(
        find.descendant(
            of: firstCard,
            matching: find.text('@panormus@notification-identity.test')),
        findsOneWidget);
    final peppeCard = find.ancestor(
        of: find.text('@peppenamir@notification-identity.test'),
        matching: find.byType(Card));
    await tester.tap(peppeCard);
    await tester.pumpAndSettle();
    expect(tester.widget<ProfileScreen>(find.byType(ProfileScreen)).actorUrl,
        peppe);
    expect(find.text('@peppenamir@notification-identity.test'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets(
      'reaction clusters retain their actor after another cluster is prepended',
      (tester) async {
    await setUpPumpEnv(tester);
    const peppe = 'https://notification-cluster.test/users/peppenamir';
    const panormus = 'https://notification-cluster.test/users/panormus';
    var items = [_like(peppe, 'peppe-1'), _like(peppe, 'peppe-2')];
    final client = FakeHttpClient();
    client.handler = (request) {
      if (request.url.path == '/_fedi3/notifications') {
        return FakeHttpResponse(body: jsonEncode({'items': items}));
      }
      if (request.url.host == 'notification-cluster.test') {
        final name = request.url.pathSegments.last;
        return FakeHttpResponse(
            body: jsonEncode({
          'type': 'Person',
          'id': request.url.toString(),
          'preferredUsername': name,
          'name': name
        }));
      }
      return FakeHttpResponse(
          body: request.url.path == '/_fedi3/stream' ? '' : '{}');
    };
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, NotificationsScreen(appState: app, active: false));
    await tester.pumpAndSettle();
    items = [
      _like(panormus, 'panormus-1'),
      _like(panormus, 'panormus-2'),
      ...items
    ];
    await tester.pump(const Duration(seconds: 15));
    await tester.pumpAndSettle();
    expect(
        find.descendant(
            of: find.byType(Card).first, matching: find.text('panormus')),
        findsOneWidget);
    expect(find.text('peppenamir'), findsOneWidget);
    await tester.tap(find.byType(Card).first);
    await tester.pumpAndSettle();
    expect(find.text('post panormus-1'), findsOneWidget);
    expect(find.text('post panormus-2'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets(
      'hidden notifications recover missed events without marking them read',
      (tester) async {
    await setUpPumpEnv(tester);
    var items = [_follow('https://poll.test/users/first')];
    final client = FakeHttpClient();
    client.handler = (request) => FakeHttpResponse(
        body: request.url.path == '/_fedi3/notifications'
            ? jsonEncode({'items': items})
            : (request.url.path == '/_fedi3/stream' ? '' : '{}'));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = buildTestAppState(
        config: buildTestConfig(),
        core: FakeCoreRuntime(),
        prefs: UiPrefs.defaults()
            .copyWith(lastNotificationsSeenMs: 1760000000000));
    await app.startCore();
    final seen = app.prefs.lastNotificationsSeenMs;
    await pumpScreen(tester, NotificationsScreen(appState: app, active: false));
    await tester.pumpAndSettle();
    expect(app.prefs.lastNotificationsSeenMs, seen);
    items = [
      {..._follow('https://poll.test/users/second'), 'ts': 1760000000001},
      ...items
    ];
    await tester.pump(const Duration(seconds: 15));
    await tester.pumpAndSettle();
    expect(find.text('second'), findsOneWidget);
    expect(app.unreadNotifications, 1);
    expect(app.prefs.lastNotificationsSeenMs, seen);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets(
      'AW-11 new notification is merged at the head without clearing the list',
      (tester) async {
    await setUpPumpEnv(tester);
    var notificationCalls = 0;
    final client = FakeHttpClient();
    client.handler = (http.BaseRequest request) async {
      final path = request.url.path;
      if (path == '/_fedi3/notifications') {
        notificationCalls++;
        final items = notificationCalls == 1
            ? [_follow('https://a.test/users/one')]
            : [
                _follow('https://a.test/users/one'),
                _follow('https://b.test/users/two')
              ];
        return FakeHttpResponse(
            body: jsonEncode({'items': items, 'next': null}));
      }
      if (path == '/_fedi3/stream') {
        return FakeHttpResponse(
          headers: const {'content-type': 'text/event-stream'},
          body: 'data: {"kind":"notification","ts_ms":1}\n\n',
        );
      }
      return FakeHttpResponse(body: '{}');
    };
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app = await _runningApp();
    await pumpScreen(tester, NotificationsScreen(appState: app));
    await tester.pumpAndSettle();

    expect(find.text('one'), findsOneWidget);
    // The SSE refresh is debounced (350 ms) and timers alone do not schedule
    // frames, so advance the clock until the stream frame arrives and the
    // debounce fires.
    for (var i = 0; i < 6 && notificationCalls < 2; i++) {
      await tester.pump(const Duration(milliseconds: 400));
      await tester.pumpAndSettle();
    }
    expect(notificationCalls, greaterThanOrEqualTo(2));
    expect(find.text('two'), findsOneWidget);

    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('AW-11b notification list keeps its items after a reload',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient();
    client.json('GET', '/_fedi3/notifications', {
      'items': [_follow('https://a.test/users/one')],
      'next': 'cursor-1',
    });
    client.route(
      'GET',
      '/_fedi3/stream',
      FakeHttpResponse(
          headers: const {'content-type': 'text/event-stream'}, body: ''),
    );
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app = await _runningApp();
    await pumpScreen(tester, NotificationsScreen(appState: app));
    await tester.pumpAndSettle();

    expect(find.text('one'), findsOneWidget);
    // Cursor is preserved: the load-more button remains available.
    expect(find.text('Load more'), findsOneWidget);

    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('AW-11d notifications from one actor are grouped and expandable',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient();
    client.json('GET', '/_fedi3/notifications', {
      'items': [
        _like('https://a.test/users/one', 'n1'),
        _like('https://a.test/users/one', 'n2'),
      ],
      'next': null,
    });
    client.route(
      'GET',
      '/_fedi3/stream',
      FakeHttpResponse(
          headers: const {'content-type': 'text/event-stream'}, body: ''),
    );
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app = await _runningApp();
    await pumpScreen(tester, NotificationsScreen(appState: app));
    await tester.pumpAndSettle();

    expect(find.text('×2'), findsOneWidget);
    expect(find.text('post n1'), findsNothing);
    await tester.tap(find.text('×2'));
    await tester.pumpAndSettle();
    expect(find.text('post n1'), findsOneWidget);
    expect(find.text('post n2'), findsOneWidget);

    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('AW-11c malformed SSE frame does not break notifications',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient();
    client.json(
        'GET', '/_fedi3/notifications', {'items': <dynamic>[], 'next': null});
    client.route(
      'GET',
      '/_fedi3/stream',
      FakeHttpResponse(
        headers: const {'content-type': 'text/event-stream'},
        body: 'data: {broken\n\ndata: {"kind":"notification","ts_ms":2}\n\n',
      ),
    );
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app = await _runningApp();
    await pumpScreen(tester, NotificationsScreen(appState: app));
    await tester.pumpAndSettle();

    expect(find.text('No notifications'), findsOneWidget);
    expect(tester.takeException(), isNull);

    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a quote shows what its author wrote, not the address quoted',
      (tester) async {
    await setUpPumpEnv(tester);
    const quoted = 'https://relay.test/users/alice/objects/1';
    final client = FakeHttpClient();
    client.handler = (request) {
      if (request.url.path == '/_fedi3/notifications') {
        return FakeHttpResponse(
            body: jsonEncode({
          'items': [
            {
              'ts': 1760000000000,
              'activity': {
                'type': 'Create',
                'actor': 'https://quote.test/users/bob',
                'object': {
                  'id': 'https://quote.test/users/bob/objects/9',
                  'type': 'Note',
                  'quoteUrl': quoted,
                  'content': '<p>Guardate qui</p><p class="quote-inline">RE: '
                      '<a href="$quoted">$quoted</a></p>',
                },
              },
            }
          ]
        }));
      }
      return FakeHttpResponse(
          body: request.url.path == '/_fedi3/stream' ? '' : '{}');
    };
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, NotificationsScreen(appState: app, active: false));
    await tester.pumpAndSettle();
    expect(find.text('Guardate qui'), findsOneWidget);
    expect(find.textContaining('RE:'), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('likes and reactions show the post and open it, not the profile',
      (tester) async {
    await setUpPumpEnv(tester);
    const actor = 'https://notification-post.test/users/panormus';
    Map<String, dynamic> interaction(String type, Object object, int ts,
            [String? emoji]) =>
        {
          'ts': ts,
          'activity': {
            'id': 'https://notification-post.test/$type/$ts',
            'type': type,
            'actor': actor,
            'object': object,
            if (emoji != null) 'content': emoji,
          },
        };
    Map<String, dynamic> note(String id, String content) => {
          'id': 'https://me.test/users/me/objects/$id',
          'type': 'Note',
          'attributedTo': 'https://me.test/users/me',
          'content': content,
        };
    const deleted = 'https://me.test/users/me/objects/deleted';
    final client = FakeHttpClient();
    client.handler = (request) => FakeHttpResponse(
        body: request.url.path == '/_fedi3/notifications'
            ? jsonEncode({
                'items': [
                  interaction('EmojiReact', note('one', '<p>first post</p>'),
                      1760000000004, '🎉'),
                  interaction(
                      'Like', note('two', '<p>second post</p>'), 1760000000003),
                  interaction('Announce', {'id': deleted, 'type': 'Tombstone'},
                      1760000000002),
                  interaction('Like', deleted, 1760000000001),
                  interaction(
                      'EmojiReact', note('media', ''), 1760000000000, '🔥'),
                ]
              })
            : (request.url.path == '/_fedi3/stream' ? '' : '{}'));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, NotificationsScreen(appState: app, active: false));
    await tester.pumpAndSettle();

    expect(find.text('🎉'), findsOneWidget);
    expect(find.text('🔥'), findsOneWidget);
    expect(find.text('Boosted your post'), findsOneWidget);
    expect(find.text('This post is no longer available'), findsNWidgets(2));
    expect(find.text('Post without text'), findsOneWidget);
    expect(find.textContaining('/objects/'), findsNothing);

    await tester.tap(find.text('This post is no longer available').first);
    await tester.pump();
    expect(find.byType(SnackBar), findsOneWidget);
    expect(find.byType(ProfileScreen), findsNothing);

    for (final (text, id) in [('first post', 'one'), ('second post', 'two')]) {
      await tester.tap(find.text(text));
      await tester.pumpAndSettle();
      final detail =
          tester.widget<NoteDetailScreen>(find.byType(NoteDetailScreen));
      expect(TimelineItem.tryFromActivity(detail.activity)?.note.id,
          'https://me.test/users/me/objects/$id');
      expect(find.byType(ProfileScreen), findsNothing);
      Navigator.of(tester.element(find.byType(NoteDetailScreen))).pop();
      await tester.pumpAndSettle();
    }

    await tester.tap(find.byType(StatusAvatar).first);
    await tester.pumpAndSettle();
    expect(tester.widget<ProfileScreen>(find.byType(ProfileScreen)).actorUrl,
        actor);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('empty pages are read until something to show or the end',
      (tester) async {
    await setUpPumpEnv(tester);
    final cursors = <String?>[];
    final client = FakeHttpClient();
    client.handler = (request) {
      if (request.url.path != '/_fedi3/notifications') {
        return FakeHttpResponse(
            body: request.url.path == '/_fedi3/stream' ? '' : '{}');
      }
      final cursor = request.url.queryParameters['cursor'];
      cursors.add(cursor);
      return FakeHttpResponse(
          body: jsonEncode(switch (cursor) {
        null => {'items': <dynamic>[], 'next': '20'},
        '20' => {'items': <dynamic>[], 'next': '10'},
        _ => {'items': <dynamic>[], 'next': null},
      }));
    };
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, NotificationsScreen(appState: app));
    await tester.pumpAndSettle();
    expect(cursors, [null, '20', '10']);
    expect(find.text('Load more'), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });
}

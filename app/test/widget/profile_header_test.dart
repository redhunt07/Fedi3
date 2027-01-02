/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/ui/screens/profile_edit_screen.dart';
import 'package:fedi3/ui/screens/profile_screen.dart';
import 'package:fedi3/ui/widgets/profile_header.dart';
import 'package:fedi3/ui/widgets/timeline_activity_card.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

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

Map<String, dynamic> _actorDoc() => {
      'type': 'Person',
      'id': 'https://fedi3.test/users/alice',
      'preferredUsername': 'alice',
      'name': 'Alice',
      'summary': '',
      'icon': {'type': 'Image', 'url': ''},
      'image': {'type': 'Image', 'url': ''},
      'inbox': 'https://fedi3.test/users/alice/inbox',
      'outbox': 'https://fedi3.test/users/alice/outbox',
      'followers': '',
      'following': '',
      'url': 'https://fedi3.test/users/alice',
    };

void main() {
  testWidgets('profile header shows the full fediverse handle', (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    client.json('GET', '/users/alice', _actorDoc());
    client.json('GET', '/_fedi3/social/status', {'status': 'accepted'});
    client.route(
      'GET',
      '/_fedi3/stream',
      FakeHttpResponse(
          headers: const {'content-type': 'text/event-stream'}, body: ''),
    );
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app = await _runningApp();
    await pumpScreen(
      tester,
      ProfileScreen(appState: app, actorUrl: 'https://fedi3.test/users/alice'),
    );
    await tester.pumpAndSettle();

    // The handle carries the host, so the raw actor URL is not duplicated.
    expect(find.text('@alice@fedi3.test'), findsOneWidget);
    expect(find.text('https://fedi3.test/users/alice'), findsNothing);
    expect(find.text('Alice'), findsWidgets);
  });

  for (final followsYou in [true, false]) {
    testWidgets('profile says who follows you: $followsYou', (tester) async {
      await setUpPumpEnv(tester);
      final client =
          FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'))
            ..json('GET', '/users/alice', _actorDoc())
            ..json('GET', '/_fedi3/social/status',
                {'status': 'none', 'follows_you': followsYou})
            ..route(
                'GET',
                '/_fedi3/stream',
                FakeHttpResponse(
                    headers: const {'content-type': 'text/event-stream'},
                    body: ''));
      CoreHttp.useTestClient(client);
      addTearDown(CoreHttp.reset);
      final app = await _runningApp();
      await pumpScreen(
        tester,
        ProfileScreen(
            appState: app, actorUrl: 'https://fedi3.test/users/alice'),
      );
      await tester.pumpAndSettle();
      expect(
          find.text('Follows you'), followsYou ? findsOneWidget : findsNothing);
      expect(find.text('Follow'), findsOneWidget);
    });
  }

  testWidgets('a page built before the core answers loads once it runs',
      (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    client.json('GET', '/users/alice', _actorDoc());
    client.json('GET', '/_fedi3/social/status', {'status': 'accepted'});
    client.route(
      'GET',
      '/_fedi3/stream',
      FakeHttpResponse(
          headers: const {'content-type': 'text/event-stream'}, body: ''),
    );
    // Right after a switch of account the core is not listening yet.
    client.sendError = const SocketException('Connection refused');
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await pumpScreen(
      tester,
      ProfileScreen(appState: app, actorUrl: 'https://fedi3.test/users/alice'),
    );
    await tester.pumpAndSettle();
    expect(find.textContaining('Connection refused'), findsOneWidget);

    client.sendError = null;
    await app.startCore();
    await tester.pumpAndSettle();
    expect(find.textContaining('Connection refused'), findsNothing);
    expect(find.text('@alice@fedi3.test'), findsOneWidget);
  });

  testWidgets('posts missing before the core answers show once it runs',
      (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    final actor = {
      ..._actorDoc(),
      'id': 'https://fedi3.test/users/early',
      'outbox': ''
    };
    // The profile is read, as from the cache; the posts need the core.
    client.json('GET', '/users/early', actor);
    client.json('GET', '/_fedi3/profile/activities', {
      'items': [
        {
          'id': 'https://fedi3.test/activities/early',
          'type': 'Create',
          'actor': actor['id'],
          'object': {
            'id': 'https://fedi3.test/notes/early',
            'type': 'Note',
            'attributedTo': actor['id'],
            'content': '<p>Post letto dopo</p>',
          },
        }
      ],
      'next': null,
    });
    client.route(
        'GET',
        '/_fedi3/stream',
        FakeHttpResponse(
            headers: const {'content-type': 'text/event-stream'}, body: ''));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await pumpScreen(
        tester, ProfileScreen(appState: app, actorUrl: actor['id'] as String));
    await tester.pumpAndSettle();
    final post = find.textContaining('Post letto dopo', findRichText: true);
    expect(post, findsNothing);

    await app.startCore();
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 200));
    await tester.drag(find.byType(NestedScrollView), const Offset(0, -500));
    for (var i = 0; i < 50 && post.evaluate().isEmpty; i++) {
      await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pump();
    }
    expect(post, findsWidgets);
  });

  testWidgets('posts read from the server of the profile offer their replies',
      (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    const id = 'https://fedi3.test/users/answered';
    final actor = {..._actorDoc(), 'id': id, 'outbox': '$id/outbox'};
    final post = {
      'id': 'https://fedi3.test/activities/old',
      'type': 'Create',
      'actor': id,
      'published': '2026-11-16T10:00:00Z',
      'object': {
        'id': 'https://fedi3.test/notes/old',
        'type': 'Note',
        'attributedTo': id,
        'published': '2026-11-16T10:00:00Z',
        'content': '<p>Un post di novembre</p>',
      },
    };
    client.json('GET', '/users/answered', actor);
    client.json('GET', '/users/answered/outbox', {
      'type': 'OrderedCollection',
      'orderedItems': [post],
    });
    // The server of the profile does not know what this device holds: the core does.
    client.json('POST', '/_fedi3/profile/hydrate', {
      'items': [
        {
          ...post,
          'object': {...post['object'] as Map, 'fedi3ReplyCount': 1},
        }
      ],
    });
    client.route(
        'GET',
        '/_fedi3/stream',
        FakeHttpResponse(
            headers: const {'content-type': 'text/event-stream'}, body: ''));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, ProfileScreen(appState: app, actorUrl: id));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 200));
    await tester.drag(find.byType(NestedScrollView), const Offset(0, -500));
    for (var i = 0;
        i < 50 && find.text('Show 1 reply').evaluate().isEmpty;
        i++) {
      await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pump();
    }
    expect(find.text('Show 1 reply'), findsOneWidget);
  });

  testWidgets('persisted profile posts remain visible without a remote outbox',
      (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    final actor = {
      ..._actorDoc(),
      'id': 'https://fedi3.test/users/cached',
      'outbox': ''
    };
    client.json('GET', '/users/cached', actor);
    client.json('GET', '/_fedi3/profile/activities', {
      'items': [
        {
          'id': 'https://fedi3.test/activities/hello',
          'type': 'Create',
          'actor': actor['id'],
          'object': {
            'id': 'https://fedi3.test/notes/hello',
            'type': 'Note',
            'attributedTo': actor['id'],
            'content': '<p>Ciao mondo persistente</p>',
          },
        }
      ],
      'next': null,
    });
    client.route(
        'GET',
        '/_fedi3/stream',
        FakeHttpResponse(
            headers: const {'content-type': 'text/event-stream'}, body: ''));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(
        tester, ProfileScreen(appState: app, actorUrl: actor['id'] as String));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 200));
    await tester.drag(find.byType(NestedScrollView), const Offset(0, -500));
    for (var i = 0;
        i < 50 &&
            find
                .textContaining('Ciao mondo persistente', findRichText: true)
                .evaluate()
                .isEmpty;
        i++) {
      await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pump();
    }
    expect(find.textContaining('Ciao mondo persistente', findRichText: true),
        findsWidgets);
  });

  testWidgets('posts do not show through the header of a turned phone',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'))
      ..json('GET', '/users/alice', _actorDoc())
      ..route(
          'GET',
          '/_fedi3/stream',
          FakeHttpResponse(
              headers: const {'content-type': 'text/event-stream'}, body: ''));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(
      tester,
      ProfileScreen(appState: app, actorUrl: 'https://fedi3.test/users/alice'),
    );
    await tester.pumpAndSettle();
    final background = tester.widget<Material>(find
        .ancestor(of: find.byType(ProfileInfo), matching: find.byType(Material))
        .first);
    expect(background.color?.a, 1);
  });

  testWidgets('reels appear only in the media gallery, stories nowhere',
      (tester) async {
    await setUpPumpEnv(tester);
    const actor = 'https://fedi3.test/users/visual';
    tester.view
      ..physicalSize = const Size(800, 2400)
      ..devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    Map<String, dynamic> post(String name, String kind,
            {String type = 'Create'}) =>
        {
          'id': 'https://fedi3.test/activities/$name',
          'type': type,
          'actor': actor,
          'object': {
            'id': 'https://fedi3.test/notes/$name',
            'type': 'Note',
            'attributedTo': actor,
            'content': '<p>$name</p>',
            if (kind.isNotEmpty) 'fedi3MediaKind': kind,
            if (kind == 'story') 'expiresAt': '2999-01-01T00:00:00Z',
            if (kind.isNotEmpty)
              'attachment': [
                {
                  'type': 'Video',
                  'mediaType': 'video/mp4',
                  'url': 'https://fedi3.test/$name.mp4',
                }
              ],
          },
        };
    final client = FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'))
      ..json(
          'GET', '/users/visual', {..._actorDoc(), 'id': actor, 'outbox': ''})
      ..json('GET', '/_fedi3/profile/activities', {
        'items': [
          post('testo', ''),
          post('reel', 'reel'),
          post('condiviso', 'reel', type: 'Announce'),
          post('storia', 'story'),
        ],
        'next': null,
      })
      ..route(
          'GET',
          '/_fedi3/stream',
          FakeHttpResponse(
              headers: const {'content-type': 'text/event-stream'}, body: ''));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, ProfileScreen(appState: app, actorUrl: actor));
    final cards = find.byType(TimelineActivityCard);
    for (var i = 0; i < 50 && cards.evaluate().isEmpty; i++) {
      await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pump();
    }
    expect(cards, findsOneWidget);
    await tester.tap(find.text('Media'));
    await tester.pumpAndSettle();
    expect(cards, findsNothing);
    expect(find.byIcon(Icons.play_arrow_rounded), findsOneWidget);
  });

  testWidgets('posts of other people do not reload the page over and over',
      (tester) async {
    await setUpPumpEnv(tester);
    const actor = 'https://fedi3.test/users/busy';
    final events = StringBuffer();
    for (var i = 0; i < 20; i++) {
      events.write('data: {"kind":"timeline","ts_ms":$i,'
          '"activity_id":"https://other.test/$i"}\n\n');
    }
    final client = FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'))
      ..json('GET', '/users/busy', {..._actorDoc(), 'id': actor, 'outbox': ''})
      ..json('GET', '/_fedi3/profile/activities', {
        'items': [
          {
            'id': 'https://fedi3.test/activities/busy',
            'type': 'Create',
            'actor': actor,
            'object': {
              'id': 'https://fedi3.test/notes/busy',
              'type': 'Note',
              'attributedTo': actor,
              'content': '<p>ciao</p>',
            },
          }
        ],
        'next': null,
      })
      ..route(
          'GET',
          '/_fedi3/stream',
          FakeHttpResponse(
              headers: const {'content-type': 'text/event-stream'},
              body: '$events'));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, ProfileScreen(appState: app, actorUrl: actor));
    Future<void> settle() async {
      for (var i = 0; i < 20; i++) {
        await tester.runAsync(
            () => Future<void>.delayed(const Duration(milliseconds: 10)));
        await tester.pump(const Duration(milliseconds: 100));
      }
    }

    int loads() =>
        client.requestsFor('GET', '/_fedi3/profile/activities').length;
    await settle();
    expect(client.requestsFor('GET', '/_fedi3/stream'), isNotEmpty);
    expect(loads(), 1);
    expect(find.byType(TimelineActivityCard), findsOneWidget);

    // One quiet refresh after a minute: the posts stay and nothing spins.
    await tester.pump(const Duration(minutes: 1));
    expect(find.byType(CircularProgressIndicator), findsNothing);
    expect(find.byType(TimelineActivityCard), findsOneWidget);
    await settle();
    expect(loads(), 2);
    expect(find.byType(TimelineActivityCard), findsOneWidget);
  });

  testWidgets('the name moves to the bar and every tab starts below it',
      (tester) async {
    await setUpPumpEnv(tester);
    tester.view
      ..physicalSize = const Size(400, 800)
      ..devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    const actor = 'https://fedi3.test/users/long';
    final client = FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'))
      ..json('GET', '/users/long',
          {..._actorDoc(), 'id': actor, 'outbox': '', 'name': 'Long'})
      ..json('GET', '/_fedi3/profile/activities', {
        'items': [
          for (var i = 0; i < 12; i++)
            {
              'id': 'https://fedi3.test/activities/$i',
              'type': 'Create',
              'actor': actor,
              'object': {
                'id': 'https://fedi3.test/notes/$i',
                'type': 'Note',
                'attributedTo': actor,
                'content': '<p>post $i</p>',
                if (i.isOdd) 'inReplyTo': 'https://other.test/n/$i',
              },
            }
        ],
        'next': null,
      });
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, ProfileScreen(appState: app, actorUrl: actor));
    await tester.pumpAndSettle();
    expect(find.text('Long'), findsWidgets);

    await tester.drag(find.byType(NestedScrollView), const Offset(0, -700));
    await tester.pumpAndSettle();
    final tabs = tester.getRect(find.byType(TabBar));
    expect(tabs.top, kToolbarHeight);
    expect(
        find.descendant(
            of: find.byType(ProfileBar), matching: find.text('Long')),
        findsOneWidget);

    await tester.tap(find.text('Replies'));
    await tester.pumpAndSettle();
    final first = find.byType(TimelineActivityCard).hitTestable().first;
    expect(tester.getTopLeft(first).dy, greaterThan(tabs.bottom - 0.01));
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('changes to the profile show at once and are not lost by mistake',
      (tester) async {
    await setUpPumpEnv(tester);
    tester.view
      ..physicalSize = const Size(400, 900)
      ..devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    CoreHttp.useTestClient(
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}')));
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(
        tester,
        Builder(
          builder: (context) => TextButton(
            onPressed: () => Navigator.of(context).push(MaterialPageRoute<void>(
                builder: (_) => ProfileEditScreen(appState: app))),
            child: const Text('open'),
          ),
        ));
    await tester.tap(find.text('open'));
    await tester.pumpAndSettle();
    TextButton save() => tester.widget(find.widgetWithText(TextButton, 'Save'));
    expect(save().onPressed, isNull);

    await tester.enterText(find.byType(TextField).first, 'New name');
    await tester.pump();
    expect(find.text('New name'), findsWidgets);
    expect(save().onPressed, isNotNull);

    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    expect(find.text('Discard the changes?'), findsOneWidget);
    await tester.tap(find.text('Keep editing'));
    await tester.pumpAndSettle();
    expect(find.byType(ProfileEditScreen), findsOneWidget);

    await tester.tap(find.widgetWithText(TextButton, 'Save'));
    await tester.pumpAndSettle();
    expect(app.config!.displayName, 'New name');
    expect(find.byType(ProfileEditScreen), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a background lies behind a clear header, and no post under it',
      (tester) async {
    await setUpPumpEnv(tester);
    tester.view
      ..physicalSize = const Size(1000, 800)
      ..devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    const actor = 'https://fedi3.test/users/sky';
    final client = FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'))
      ..json('GET', '/users/sky', {
        ..._actorDoc(),
        'id': actor,
        'outbox': '',
        'backgroundUrl': {'type': 'Image', 'url': 'https://fedi3.test/sky.gif'},
      });
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, ProfileScreen(appState: app, actorUrl: actor));
    await tester.pumpAndSettle();
    final backdrop =
        tester.widget<ProfileBackdrop>(find.byType(ProfileBackdrop));
    expect(backdrop.url, 'https://fedi3.test/sky.gif');
    expect(tester.getSize(find.byType(ProfileBackdrop)), const Size(1000, 800));
    final header = tester.widget<Material>(find
        .ancestor(of: find.byType(ProfileInfo), matching: find.byType(Material))
        .first);
    expect(header.color?.a, 0);
    final clip = tester
        .widgetList<ClipRect>(find.byType(ClipRect))
        .map((c) => c.clipper)
        .whereType<BelowHeader>()
        .single;
    expect(clip.getClip(const Size(1000, 800)).top,
        kToolbarHeight + kTextTabBarHeight);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a background can be removed from the profile', (tester) async {
    await setUpPumpEnv(tester);
    tester.view
      ..physicalSize = const Size(400, 1200)
      ..devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    CoreHttp.useTestClient(
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}')));
    addTearDown(CoreHttp.reset);
    final app = buildTestAppState(
        config: buildTestConfig()
            .copyWith(backgroundUrl: 'https://fedi3.test/sky.gif'),
        core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, ProfileEditScreen(appState: app));
    await tester.pumpAndSettle();
    await tester.tap(find.bySemanticsLabel('Page background').last);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Remove image'));
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(TextButton, 'Save'));
    await tester.pumpAndSettle();
    expect(app.config!.backgroundUrl, '');
    await tester.pumpWidget(const SizedBox());
  });
}

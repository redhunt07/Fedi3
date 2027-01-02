/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/core_config.dart';
import 'package:fedi3/model/profile_style.dart';
import 'package:fedi3/state/pinned_posts.dart';
import 'package:fedi3/ui/screens/profile_edit_screen.dart';
import 'package:fedi3/ui/screens/profile_screen.dart';
import 'package:fedi3/ui/widgets/accent_dot.dart';
import 'package:fedi3/ui/widgets/avatar_frame.dart';
import 'package:fedi3/ui/widgets/profile_header.dart';
import 'package:fedi3/ui/widgets/profile_name.dart';
import 'package:fedi3/ui/widgets/timeline_activity_card.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

const _public = 'https://www.w3.org/ns/activitystreams#Public';

Map<String, dynamic> _actor(String id, [Map<String, dynamic>? more]) => {
      'type': 'Person',
      'id': id,
      'preferredUsername': 'someone',
      'name': 'Someone',
      'outbox': '',
      ...?more,
    };

Map<String, dynamic> _post(String actor, String name) => {
      'id': '$actor/$name',
      'type': 'Note',
      'attributedTo': actor,
      'content': '<p>$name</p>',
      'to': [_public],
    };

FakeHttpClient _client() {
  final client = FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'))
    ..route(
        'GET',
        '/_fedi3/stream',
        FakeHttpResponse(
            headers: const {'content-type': 'text/event-stream'}, body: ''));
  CoreHttp.useTestClient(client);
  addTearDown(CoreHttp.reset);
  addTearDown(PinnedPosts.instance.clear);
  return client;
}

Future<void> _settle(WidgetTester tester) async {
  for (var i = 0; i < 20; i++) {
    await tester
        .runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
    await tester.pump(const Duration(milliseconds: 100));
  }
}

Future<void> _openProfile(WidgetTester tester, String id) async {
  tester.view
    ..physicalSize = const Size(800, 2400)
    ..devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final app =
      buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
  await app.startCore();
  await pumpScreen(tester, ProfileScreen(appState: app, actorUrl: id));
  await _settle(tester);
}

void main() {
  testWidgets('posts pinned on another server are first, and only once',
      (tester) async {
    await setUpPumpEnv(tester);
    const actor = 'https://fedi3.test/users/masto';
    _client()
      ..json('GET', '/users/masto',
          _actor(actor, {'featured': '$actor/collections/featured'}))
      ..json('GET', '/users/masto/collections/featured', {
        'type': 'OrderedCollection',
        'orderedItems': [
          _post(actor, 'vecchio'),
          // Nobody can pin what another one wrote.
          _post('https://other.test/u', 'altrui'),
        ],
      })
      ..json('GET', '/_fedi3/profile/activities', {
        'items': [
          for (final name in ['nuovo', 'vecchio'])
            {
              'id': '$actor/$name/activity',
              'type': 'Create',
              'actor': actor,
              'object': _post(actor, name),
            }
        ],
        'next': null,
      });
    await _openProfile(tester, actor);
    expect(find.text('Pinned'), findsOneWidget);
    final cards = tester
        .widgetList<TimelineActivityCard>(find.byType(TimelineActivityCard))
        .map((card) => (card.activity['object'] as Map)['content']);
    expect(cards, ['<p>vecchio</p>', '<p>nuovo</p>']);
  });

  testWidgets('a post is pinned to the own profile from its menu',
      (tester) async {
    await setUpPumpEnv(tester);
    const actor = 'https://example.test/users/alice';
    final post = _post(actor, 'ciao');
    final client = _client()
      ..json('GET', '/users/alice', _actor(actor))
      ..json('GET', '/_fedi3/object', post)
      ..json('GET', '/_fedi3/profile/pinned', {'ids': <String>[]})
      ..json('POST', '/_fedi3/profile/pinned', {
        'ids': [post['id']]
      })
      ..json('GET', '/_fedi3/profile/activities', {
        'items': [
          {
            'id': '$actor/a',
            'type': 'Create',
            'actor': actor,
            'object': post,
          }
        ],
        'next': null,
      });
    await _openProfile(tester, actor);
    expect(find.text('Pinned'), findsNothing);
    await tester.tap(find.byIcon(Icons.more_horiz_rounded).last);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Pin to profile'));
    await _settle(tester);
    expect(client.requestBodies.where((body) => body.contains('pinned')), [
      jsonEncode({'id': post['id'], 'pinned': true})
    ]);
    expect(find.text('Pinned'), findsOneWidget);
    expect(find.byType(TimelineActivityCard), findsOneWidget);
  });

  testWidgets('the page takes the color, the frame and the name of its account',
      (tester) async {
    await setUpPumpEnv(tester);
    const actor = 'https://fedi3.test/users/styled';
    _client().json(
        'GET',
        '/users/styled',
        _actor(actor, {
          'fedi3Profile': {
            'style': {
              'accent': '#ffc542',
              'frame': 'orbit',
              'nameFont': 'pixel',
              'nameEffect': 'rainbow',
            }
          }
        }));
    await _openProfile(tester, actor);
    final info = tester.element(find.byType(ProfileInfo));
    final page = tester.element(find.byType(ProfileScreen));
    expect(Theme.of(info).colorScheme.primary,
        isNot(Theme.of(page).colorScheme.primary));
    final name = tester.widget<Text>(find.descendant(
        of: find.byType(ProfileName), matching: find.byType(Text)));
    expect(name.semanticsLabel, 'Someone');
    expect(name.style?.fontFamily, 'Fedi3Pixel');
    expect(
        tester
            .widget<AvatarFrameView>(find.byType(AvatarFrameView))
            .style
            .frame,
        AvatarFrame.orbit);
  });

  testWidgets('a frame moves only on the page, and not with less motion',
      (tester) async {
    Future<int> layers({required bool animate, bool still = false}) async {
      await tester.pumpWidget(MaterialApp(
        home: MediaQuery(
          data: MediaQueryData(disableAnimations: still),
          child: Center(
            child: AvatarFrameView(
              style: const ProfileStyle(frame: AvatarFrame.neon),
              size: 48,
              animate: animate,
              child: const SizedBox(),
            ),
          ),
        ),
      ));
      return find
          .descendant(
              of: find.byType(AvatarFrameView),
              matching: find.byType(RepaintBoundary))
          .evaluate()
          .length;
    }

    expect(await layers(animate: false), 0);
    expect(await layers(animate: true, still: true), 0);
    expect(await layers(animate: true), 1);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('the style is chosen in the edit page, and can be taken away',
      (tester) async {
    await setUpPumpEnv(tester);
    _client();
    tester.view
      ..physicalSize = const Size(800, 3000)
      ..devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final app = buildTestAppState(
        config: buildTestConfig()
            .copyWith(profileStyle: const {'frame': 'neon', 'later': 'x'}),
        core: FakeCoreRuntime());
    await pumpScreen(tester, ProfileEditScreen(appState: app));
    await tester.tap(find.byType(AccentDot).first);
    await tester.pump();
    await tester.tap(find.text('None'));
    await tester.pump();
    await tester.tap(find.byTooltip('Pixel'));
    await tester.pump();
    await tester.tap(find.text('Save'));
    await _settle(tester);
    final CoreConfig saved = app.config!;
    expect(saved.profileStyle,
        {'accent': '#7c6cf6', 'nameFont': 'pixel', 'later': 'x'});
    expect(saved.toCoreStartJson()['profile_style'], saved.profileStyle);
  });
}

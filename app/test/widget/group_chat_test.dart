/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:camera/camera.dart';
import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/ui_prefs.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/ui/screens/chat_screen.dart';
import 'package:fedi3/ui/screens/chat_thread_screen.dart';
import 'package:fedi3/ui/screens/group_info_screen.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_camera.dart';
import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

const _bob = 'https://fedi3.test/users/bob';
String get _self {
  final c = buildTestConfig();
  return '${c.publicBaseUrl}/users/${c.username}';
}

Map<String, dynamic> _group(String role, {bool canSend = true}) {
  final admin = role == 'owner' || role == 'admin';
  return {
    'items': [
      if (role.isNotEmpty) {'actor_id': _self, 'role': role},
      {'actor_id': _bob, 'role': role == 'owner' ? 'member' : 'owner'},
      {'actor_id': 'https://fedi3.test/users/carl', 'role': 'member'},
    ],
    'group': {
      'title': 'Founders',
      'about': 'Who started it',
      'role': role,
      'owner': role == 'owner' ? _self : _bob,
      'rules': {'send': canSend, 'add': true, 'info': admin, 'pin': false},
      'can_send': role.isNotEmpty && (canSend || admin),
      'can_add': role.isNotEmpty,
      'can_edit': admin,
      'can_pin': admin,
      'can_manage': admin,
    },
  };
}

Map<String, dynamic> _message(String id, int ms, String text,
        {String sender = _bob, String? replyTo}) =>
    {
      'message_id': id,
      'thread_id': 't1',
      'sender_actor': sender,
      'sender_device': 'dev',
      'created_at_ms': ms,
      'deleted': false,
      'body_json': jsonEncode({
        'op': 'message',
        'text': text,
        if (replyTo != null) 'reply_to': replyTo
      }),
    };

FakeHttpClient _client(Map<String, dynamic> members,
    [List<Map<String, dynamic>> messages = const []]) {
  final client = FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
  client.json('GET', '/_fedi3/chat/thread/members', members);
  client.json(
      'GET', '/_fedi3/chat/threads/t1', {'items': messages, 'next': null});
  client.json('POST', '/_fedi3/chat/status', {'statuses': <String, dynamic>{}});
  client.json('POST', '/_fedi3/chat/reactions', {'items': <dynamic>[]});
  CoreHttp.useTestClient(client);
  addTearDown(CoreHttp.reset);
  return client;
}

Future<AppState> _app([UiPrefs? prefs]) async {
  final app = buildTestAppState(
      config: buildTestConfig(), core: FakeCoreRuntime(), prefs: prefs);
  await app.startCore();
  return app;
}

/// Preferences are written to a real file: wait for it between the frames.
Future<void> _until(WidgetTester tester, bool Function() done,
    {int rounds = 300}) async {
  for (var i = 0; i < rounds && !done(); i++) {
    await tester
        .runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
    await tester.pump(const Duration(milliseconds: 20));
  }
}

Widget _chat(AppState app) => ChatThreadScreen(
    appState: app, threadId: 't1', title: 'Group', isGroup: true);

void main() {
  for (final (role, menus) in [('owner', 2), ('admin', 1), ('member', 0)]) {
    testWidgets('the page of a group as its $role sees it', (tester) async {
      await setUpPumpEnv(tester);
      tester.view.physicalSize = const Size(420, 2400);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final client = _client(_group(role));
      final app = await _app();
      await pumpScreen(tester,
          GroupInfoScreen(appState: app, threadId: 't1', title: 'Group'));
      await tester.pumpAndSettle();

      expect(find.text('Founders'), findsOneWidget);
      expect(find.text('Who started it'), findsOneWidget);
      expect(find.text('3 members'), findsNWidgets(2));
      // Nobody removes the owner, or oneself.
      expect(find.byType(PopupMenuButton<String>), findsNWidgets(menus));
      expect(find.text('What members can do'),
          role == 'member' ? findsNothing : findsOneWidget);
      expect(find.text('Delete group'),
          role == 'owner' ? findsOneWidget : findsNothing);

      if (role == 'owner') {
        client.json('POST', '/_fedi3/chat/thread/members', {'ok': true});
        await tester.tap(find.byType(PopupMenuButton<String>).first);
        await tester.pumpAndSettle();
        await tester.tap(find.text('Make administrator'));
        await tester.pumpAndSettle();
        expect(
            client.requestBodies
                .any((body) => body.contains('"roles":{"$_bob":"admin"}')),
            isTrue);
      }
      await tester.pumpWidget(const SizedBox());
    });
  }

  testWidgets('who was removed or silenced cannot write', (tester) async {
    await setUpPumpEnv(tester);
    for (final (members, words) in [
      (_group(''), 'You are no longer in this group'),
      (_group('member', canSend: false), 'Only administrators can write'),
    ]) {
      _client(members, [_message('m1', 1000, 'hello')]);
      final app = await _app();
      await pumpScreen(tester, _chat(app));
      await tester.pumpAndSettle();
      expect(find.text('Founders'), findsOneWidget);
      expect(find.textContaining(words), findsOneWidget);
      expect(find.byType(TextField), findsNothing);
      await tester.pumpWidget(const SizedBox());
    }
  });

  testWidgets('a quote leads to the message it answers', (tester) async {
    await setUpPumpEnv(tester);
    _client(_group('member'), [
      _message('last', 90000, 'I agree', replyTo: 'm1'),
      for (var i = 50; i > 0; i--) _message('m$i', i * 1000, 'line $i'),
    ]);
    final app = await _app();
    await pumpScreen(tester, _chat(app));
    await tester.pumpAndSettle();
    expect(find.text('line 2'), findsNothing);
    await tester.tap(find.text('line 1'));
    for (var i = 0; i < 40; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }
    expect(find.text('line 2').hitTestable(), findsOneWidget);
    await tester.pumpAndSettle();
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('an administrator deletes the message of a member for everybody',
      (tester) async {
    await setUpPumpEnv(tester);
    for (final role in ['admin', 'member']) {
      final client =
          _client(_group(role), [_message('m1', 1000, 'something bad')]);
      final app = await _app();
      await pumpScreen(tester, _chat(app));
      await tester.pumpAndSettle();
      await tester.longPress(find.text('something bad'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Delete'));
      await tester.pumpAndSettle();
      expect(find.text('Delete for me'), findsOneWidget);
      final everybody = find.text('Delete for everyone');
      expect(everybody, role == 'admin' ? findsOneWidget : findsNothing);
      await tester
          .tap(role == 'admin' ? everybody : find.text('Delete for me'));
      await tester.pumpAndSettle();
      final body = client.requestBodies.firstWhere(
          (body) => body.contains('"message_id":"m1"') && body.contains('for'),
          orElse: () => '');
      expect(body.contains('"for_me":true'), role == 'member');
      await tester.pumpWidget(const SizedBox());
    }
  });

  testWidgets('what was being written waits in the chat', (tester) async {
    await setUpPumpEnv(tester);
    _client(_group('member'));
    final app = await _app();
    await pumpScreen(tester, _chat(app));
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(TextField), 'half a thought');
    await tester.pumpWidget(const SizedBox());
    await _until(tester, () => app.prefs.chatDrafts.isNotEmpty);
    expect(app.prefs.chatDrafts['t1'], 'half a thought');
    await pumpScreen(tester, _chat(app));
    await tester.pumpAndSettle();
    expect(find.text('half a thought'), findsOneWidget);
    await tester.enterText(find.byType(TextField), '');
    await tester.pumpWidget(const SizedBox());
    await _until(tester, () => app.prefs.chatDrafts.isEmpty);
    expect(app.prefs.chatDrafts, isEmpty);
  });

  testWidgets('the list counts unread messages and mutes a chat',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = _client(_group('member'));
    client.json('GET', '/_fedi3/chat/threads', {
      'items': [
        {
          'thread_id': 't1',
          'kind': 'group',
          'title': 'Founders',
          'created_at_ms': 1000,
          'updated_at_ms': 2000,
          'last_message_ms': 2000,
          'last_message_preview': 'hello',
          'last_message_sender': _bob,
          'unread': 7,
        },
      ],
      'next': null,
    });
    final app = await _app();
    await pumpScreen(tester, ChatScreen(appState: app));
    await tester.pumpAndSettle();
    expect(find.text('7'), findsOneWidget);
    expect(find.text('bob: hello'), findsOneWidget);

    await tester.longPress(find.text('Founders'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Mute'));
    await _until(tester, () => app.prefs.mutedChats.isNotEmpty);
    await tester.pumpAndSettle();
    expect(app.prefs.mutedChats, ['t1']);
    expect(find.byIcon(Icons.notifications_off_rounded), findsWidgets);
    await tester.pumpWidget(const SizedBox());
  });

  for (final platform in [TargetPlatform.android, TargetPlatform.windows]) {
    for (final scale in [0.85, 1.0, 1.5]) {
      testWidgets('the message bar is on one line, ${platform.name} $scale',
          (tester) async {
        debugDefaultTargetPlatformOverride = platform;
        await setUpPumpEnv(tester);
        _client(_group('member'));
        final app = await _app();
        await pumpScreen(tester, _chat(app), textScale: scale);
        await tester.pumpAndSettle();
        final bar = [
          find.byIcon(Icons.add_circle_outline_rounded),
          find.byType(EditableText),
          find.byIcon(Icons.emoji_emotions_outlined),
          if (platform == TargetPlatform.android)
            find.byIcon(Icons.photo_camera_outlined),
          find.byIcon(Icons.mic_rounded),
        ].map((part) => tester.getCenter(part).dy);
        for (final y in bar) {
          expect(y, closeTo(bar.first, 1));
        }
        expect(find.byTooltip('Camera'),
            platform == TargetPlatform.android ? findsOneWidget : findsNothing);
        await tester.pumpWidget(const SizedBox());
        debugDefaultTargetPlatformOverride = null;
      });
    }
  }

  testWidgets('a photo taken in the chat is sent with its caption',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = _client(_group('member'));
    client.json('POST', '/_fedi3/chat/media', {
      'id': 'p1',
      'url': 'https://fedi3.test/media/p1',
      'mediaType': 'image/jpeg',
    });
    client.json('POST', '/_fedi3/chat/send', {'message_id': 'sent'});
    useFakeCamera();
    final app = await _app();
    await pumpScreen(tester, _chat(app));
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(TextField), 'later');
    await tester.enterText(find.byType(TextField), '');
    await tester.pump();
    await tester.tap(find.byTooltip('Camera'));
    await _until(
        tester, () => find.byType(CameraPreview).evaluate().isNotEmpty);
    await tester.pump(const Duration(seconds: 1));
    expect(find.text('PHOTO'), findsOneWidget);
    expect(find.text('VIDEO'), findsOneWidget);
    await tester.tap(find.bySemanticsLabel('Take photo'));
    await _until(tester, () => find.text('Send').evaluate().isNotEmpty);
    await tester.enterText(find.byType(TextField).last, 'the hut');
    await tester.tap(find.text('Send'));
    await _until(tester,
        () => client.requestsFor('POST', '/_fedi3/chat/send').isNotEmpty);
    final sent =
        client.requestBodies.lastWhere((body) => body.contains('the hut'));
    expect(sent, contains('https://fedi3.test/media/p1'));
    await tester.pumpWidget(const SizedBox());
    await _until(tester, () => false, rounds: 10);
  });
}

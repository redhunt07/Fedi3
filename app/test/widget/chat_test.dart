/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/ui/screens/chat_screen.dart';
import 'package:fedi3/ui/screens/chat_search_screen.dart';
import 'package:fedi3/ui/screens/chat_thread_screen.dart';
import 'package:fedi3/ui/screens/media_viewer_screen.dart';
import 'package:fedi3/ui/widgets/chat/message_parts.dart';
import 'package:fedi3/ui/widgets/inline_media_tile.dart';
import 'package:fedi3/ui/screens/profile_screen.dart';
import 'package:fedi3/ui/widgets/voice/voice_recorder.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:media_kit/media_kit.dart';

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

Map<String, dynamic> _attachmentMessage({
  required String attachmentId,
  required String url,
  required String mediaType,
  required String name,
}) {
  return {
    'message_id': 'm-$attachmentId',
    'thread_id': 't1',
    'sender_actor': 'https://fedi3.test/users/bob',
    'sender_device': 'dev',
    'created_at_ms': 1000,
    'edited_at_ms': null,
    'deleted': false,
    'body_json': jsonEncode({
      'op': 'message',
      'text': '',
      'attachments': [
        {
          'id': attachmentId,
          'url': url,
          'mediaType': mediaType,
          'name': name,
        }
      ],
    }),
  };
}

FakeHttpClient _attachmentClient(Map<String, dynamic> message) {
  final client = FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
  client.json('GET', '/_fedi3/chat/threads/t1', {
    'items': [message],
    'next': null,
  });
  client.json('POST', '/_fedi3/chat/status', {'statuses': <String, dynamic>{}});
  client.json('POST', '/_fedi3/chat/reactions', {'items': <dynamic>[]});
  client.route(
    'GET',
    '/_fedi3/stream',
    FakeHttpResponse(
        headers: const {'content-type': 'text/event-stream'}, body: ''),
  );
  return client;
}

Map<String, dynamic> _textMessage(String id, int at, String text,
        {int? editedAt}) =>
    {
      'message_id': id,
      'thread_id': 't1',
      'sender_actor': 'https://fedi3.test/users/bob',
      'sender_device': 'dev',
      'created_at_ms': at,
      'edited_at_ms': editedAt,
      'deleted': false,
      'body_json': jsonEncode({'op': 'message', 'text': text}),
    };

void main() {
  testWidgets('an open chat shows edits and keeps the reactions it has',
      (tester) async {
    await setUpPumpEnv(tester);
    Future<void> settle() async {
      for (var i = 0; i < 6; i++) {
        await tester.pump(const Duration(milliseconds: 50));
      }
    }

    final client = _attachmentClient(_textMessage('m1', 1000, 'before'));
    client.json('POST', '/_fedi3/chat/reactions', {
      'items': [
        {
          'message_id': 'm1',
          'reactions': [
            {'reaction': '🦊', 'count': 2, 'me': false}
          ],
        }
      ],
    });
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(
        tester, ChatThreadScreen(appState: app, threadId: 't1', title: 'Bob'));
    await settle();
    expect(find.text('before'), findsOneWidget);
    expect(find.textContaining('🦊'), findsOneWidget);

    // The same message, edited: its id has not changed.
    client.json('GET', '/_fedi3/chat/threads/t1', {
      'items': [_textMessage('m1', 1000, 'after', editedAt: 2000)],
      'next': null,
    });
    await tester.pump(const Duration(seconds: 15));
    await settle();
    expect(find.text('after'), findsOneWidget);

    // A new message: only its reactions are asked for.
    client.json('GET', '/_fedi3/chat/threads/t1', {
      'items': [
        _textMessage('m2', 3000, 'new one'),
        _textMessage('m1', 1000, 'after', editedAt: 2000),
      ],
      'next': null,
    });
    client.json('POST', '/_fedi3/chat/reactions', {'items': <dynamic>[]});
    await tester.pump(const Duration(seconds: 15));
    await settle();
    expect(find.text('new one'), findsOneWidget);
    expect(find.textContaining('🦊'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('messages are grouped by day and author, a drag answers one',
      (tester) async {
    await setUpPumpEnv(tester);
    final noon = DateTime(2024, 5, 4, 12).millisecondsSinceEpoch;
    const minute = 60000;
    final client = _attachmentClient(const {});
    client.json('GET', '/_fedi3/chat/threads/t1', {
      'items': [
        _textMessage('m4', noon + 24 * 60 * minute, 'next day'),
        _textMessage('m3', noon + 30 * minute, 'much later'),
        _textMessage('m2', noon + minute, 'right after'),
        _textMessage('m1', noon, 'first'),
      ],
      'next': null,
    });
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(
        tester, ChatThreadScreen(appState: app, threadId: 't1', title: 'Bob'));
    await tester.pumpAndSettle();

    expect(find.byType(DaySeparator), findsNWidgets(2));
    expect(find.text('May 4, 2024'), findsOneWidget);
    double top(String text) => tester.getTopLeft(find.text(text)).dy;
    expect(top('right after') - top('first'),
        lessThan(top('much later') - top('right after')));

    // Half way nothing happens, further it answers.
    await tester.drag(find.text('first'), const Offset(50, 0));
    await tester.pumpAndSettle();
    expect(find.byType(QuotedMessage), findsNothing);
    await tester.drag(find.text('first'), const Offset(120, 0));
    await tester.pumpAndSettle();
    expect(tester.widget<QuotedMessage>(find.byType(QuotedMessage)).preview,
        'first');
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a message that arrives while reading back is announced',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = _attachmentClient(const {});
    final old = [
      for (var i = 40; i > 0; i--) _textMessage('m$i', i * 1000, 'line $i'),
    ];
    client.json('GET', '/_fedi3/chat/threads/t1', {'items': old, 'next': null});
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(
        tester, ChatThreadScreen(appState: app, threadId: 't1', title: 'Bob'));
    await tester.pumpAndSettle();
    await tester.drag(find.byType(ListView), const Offset(0, 700));
    await tester.pumpAndSettle();
    expect(find.text('line 40'), findsNothing);

    client.json('GET', '/_fedi3/chat/threads/t1', {
      'items': [_textMessage('m41', 41000, 'news'), ...old],
      'next': null,
    });
    await tester.pump(const Duration(seconds: 15));
    await tester.pumpAndSettle();
    expect(find.text('news'), findsNothing);
    expect(tester.widget<Badge>(find.byType(Badge)).isLabelVisible, isTrue);
    await tester.tap(find.byTooltip('Go to the latest message'));
    await tester.pumpAndSettle();
    expect(find.text('news'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  for (final (role, group) in [
    ('member', true),
    ('admin', true),
    ('owner', false),
  ]) {
    testWidgets(
        'members of a ${group ? 'group' : 'direct chat'} seen by the $role',
        (tester) async {
      await setUpPumpEnv(tester);
      final client = _attachmentClient(_textMessage('m1', 1000, 'hello'));
      final self = buildTestConfig();
      client.json('GET', '/_fedi3/chat/thread/members', {
        'items': [
          {
            'actor_id': '${self.publicBaseUrl}/users/${self.username}',
            'role': role
          },
          {'actor_id': 'https://fedi3.test/users/bob', 'role': 'member'},
        ],
      });
      CoreHttp.useTestClient(client);
      addTearDown(CoreHttp.reset);
      final app = await _runningApp();
      await pumpScreen(
          tester,
          ChatThreadScreen(
              appState: app, threadId: 't1', title: 'Chat', isGroup: group));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Actions'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Members'));
      await tester.pumpAndSettle();
      final dialog = find.byType(AlertDialog);
      // Everybody can add people to a group, only who runs it removes them.
      expect(find.descendant(of: dialog, matching: find.byType(TextField)),
          group ? findsOneWidget : findsNothing);
      expect(find.byTooltip('Remove member'),
          role == 'admin' ? findsOneWidget : findsNothing);
      await tester.pumpWidget(const SizedBox());
    });
  }

  testWidgets(
      'composer stays above Android navigation and recovers missed messages',
      (tester) async {
    await setUpPumpEnv(tester);
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(360, 760);
    tester.view.padding = const FakeViewPadding(bottom: 48);
    tester.view.viewPadding = const FakeViewPadding(bottom: 48);
    addTearDown(() {
      tester.view.resetPhysicalSize();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPadding();
      tester.view.resetViewPadding();
    });
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{"items":[]}'));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester,
        ChatThreadScreen(appState: app, threadId: 'safe-chat', title: 'Chat'));
    await tester.pumpAndSettle();
    // With nothing to send, the button records a voice message.
    expect(tester.getBottomRight(find.byIcon(Icons.mic_rounded)).dy,
        lessThanOrEqualTo(712));
    final before =
        client.requestsFor('GET', '/_fedi3/chat/threads/safe-chat').length;
    // The thread poll is a 15 s safety net now, so the fake clock must pass it.
    await tester.pump(const Duration(seconds: 16));
    await tester.pumpAndSettle();
    expect(client.requestsFor('GET', '/_fedi3/chat/threads/safe-chat').length,
        greaterThan(before));
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a message that failed stays in the chat and can be tried again',
      (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    client.json('GET', '/_fedi3/chat/threads/t1', {'items': [], 'next': null});
    client.route('POST', '/_fedi3/chat/send',
        FakeHttpResponse(statusCode: 503, body: 'offline'));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester,
        ChatThreadScreen(appState: app, threadId: 't1', title: 'Thread'));
    await tester.pumpAndSettle();
    const draft =
        '  A long message that must survive a network error.\nSecond line.  ';
    final field = find.byType(TextField).last;
    await tester.enterText(field, draft);
    await tester.pump();
    await tester.tap(find.byIcon(Icons.send_rounded));
    await tester.pumpAndSettle();
    expect(tester.widget<TextField>(field).controller!.text, isEmpty);
    expect(find.textContaining('Could not send'), findsOneWidget);
    expect(find.textContaining('must survive a network error'), findsOneWidget);

    // It is still there after leaving the chat.
    await tester.pumpWidget(const SizedBox());
    await pumpScreen(tester,
        ChatThreadScreen(appState: app, threadId: 't1', title: 'Thread'));
    await tester.pumpAndSettle();
    client.json('POST', '/_fedi3/chat/send', {'message_id': 'sent'});
    await tester.tap(find.widgetWithText(TextButton, 'Retry'));
    await tester.pumpAndSettle();
    expect(find.textContaining('Could not send'), findsNothing);
    final indices = [
      for (var i = 0; i < client.requests.length; i++)
        if (client.requests[i].url.path == '/_fedi3/chat/send') i
    ];
    expect(indices, hasLength(2));
    final first = jsonDecode(client.requestBodies[indices[0]]) as Map;
    final second = jsonDecode(client.requestBodies[indices[1]]) as Map;
    expect(first['client_message_id'], isNotEmpty);
    expect(second['client_message_id'], first['client_message_id']);
    expect(second['text'], draft.trim());
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a slow send never holds the field nor sends twice',
      (tester) async {
    await setUpPumpEnv(tester);
    final stored = <Map<String, dynamic>>[];
    final answers = <Completer<void>>[];
    final client = _attachmentClient(_textMessage('m0', 1000, 'hi'));
    client.handler = (request) async {
      final path = request.url.path;
      if (path == '/_fedi3/chat/send') {
        final body = jsonDecode((request as http.Request).body) as Map;
        final answer = Completer<void>();
        answers.add(answer);
        await answer.future;
        final id = 'sent-${stored.length + 1}';
        stored.insert(0, {
          ..._textMessage(id, DateTime.now().millisecondsSinceEpoch,
              body['text'] as String),
          'sender_actor': 'https://example.test/users/alice',
        });
        return FakeHttpResponse(body: jsonEncode({'message_id': id}));
      }
      if (path == '/_fedi3/chat/threads/t1') {
        return FakeHttpResponse(
            body: jsonEncode({
          'items': [...stored, _textMessage('m0', 1000, 'hi')],
          'next': null,
        }));
      }
      return client.routes['${request.method} $path'] ??
          FakeHttpResponse(body: '{}');
    };
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester,
        ChatThreadScreen(appState: app, threadId: 't1', title: 'Thread'));
    await tester.pumpAndSettle();

    final field = find.byType(TextField).last;
    String draft() => tester.widget<TextField>(field).controller!.text;
    await tester.enterText(field, 'first');
    for (var i = 0; i < 4; i++) {
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    }
    await tester.sendKeyDownEvent(LogicalKeyboardKey.enter);
    await tester.sendKeyRepeatEvent(LogicalKeyboardKey.enter);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    // In the chat and out of the field before the core answers.
    expect(draft(), isEmpty);
    expect(find.text('first'), findsOneWidget);
    expect(answers, hasLength(1));

    // Written meanwhile: it leaves after the first, on its own.
    await tester.enterText(field, 'second');
    await tester.pump();
    await tester.tap(find.byIcon(Icons.send_rounded));
    await tester.pump();
    // The button is now the microphone: the end of a double tap.
    await tester.tap(find.byIcon(Icons.mic_rounded));
    await tester.pump();
    expect(find.byType(VoiceRecorder), findsNothing);
    await tester.enterText(field, 'a draft');
    expect(answers, hasLength(1));

    answers[0].complete();
    await tester.pumpAndSettle();
    expect(answers, hasLength(2));
    answers[1].complete();
    await tester.pumpAndSettle();

    expect(answers, hasLength(2));
    expect(find.text('first'), findsOneWidget);
    expect(find.text('second'), findsOneWidget);
    expect(tester.getTopLeft(find.text('first')).dy,
        lessThan(tester.getTopLeft(find.text('second')).dy));
    expect(draft(), 'a draft');
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('AW-09 chat sends the typed message with the correct payload',
      (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    client.json(
        'GET', '/_fedi3/chat/threads/t1', {'items': <dynamic>[], 'next': null});
    client
        .json('POST', '/_fedi3/chat/status', {'statuses': <String, dynamic>{}});
    client.json('POST', '/_fedi3/chat/reactions', {'items': <dynamic>[]});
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
      ChatThreadScreen(appState: app, threadId: 't1', title: 'Thread'),
    );
    await tester.pumpAndSettle();

    await tester.enterText(find.byType(TextField).last, 'hello from the test');
    await tester.pump();
    await tester.tap(find.byIcon(Icons.send_rounded));
    await tester.pumpAndSettle();

    final sends = client.requestsFor('POST', '/_fedi3/chat/send');
    expect(sends, hasLength(1));
    final index =
        client.requests.indexWhere((r) => r.url.path == '/_fedi3/chat/send');
    final payload =
        jsonDecode(client.requestBodies[index]) as Map<String, dynamic>;
    expect(payload['thread_id'], 't1');
    expect(payload['text'], 'hello from the test');
  });

  testWidgets('AW-09f chat sends on Enter and inserts newline on Alt+Enter',
      (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    client.json(
        'GET', '/_fedi3/chat/threads/t1', {'items': <dynamic>[], 'next': null});
    client
        .json('POST', '/_fedi3/chat/status', {'statuses': <String, dynamic>{}});
    client.json('POST', '/_fedi3/chat/reactions', {'items': <dynamic>[]});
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
      ChatThreadScreen(appState: app, threadId: 't1', title: 'Thread'),
    );
    await tester.pumpAndSettle();

    final field = find.byType(TextField).last;
    await tester.enterText(field, 'sent with enter');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();

    expect(client.requestsFor('POST', '/_fedi3/chat/send'), hasLength(1));
    final composer = tester.widget<TextField>(field);
    expect(composer.focusNode?.hasFocus, isTrue);

    await tester.enterText(field, 'first line');
    await tester.sendKeyDownEvent(LogicalKeyboardKey.altLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.altLeft);
    await tester.pump();

    final controller = tester.widget<TextField>(field).controller!;
    expect(controller.text, contains('\n'));
    expect(client.requestsFor('POST', '/_fedi3/chat/send'), hasLength(1));
  });

  testWidgets('AW-09b chat search filters loaded messages', (tester) async {
    await setUpPumpEnv(tester);
    Map<String, dynamic> message(String id, String text, int at) => {
          'message_id': id,
          'thread_id': 't1',
          'sender_actor': 'https://fedi3.test/users/alice',
          'sender_device': 'dev',
          'created_at_ms': at,
          'edited_at_ms': null,
          'deleted': false,
          'body_json': jsonEncode({'op': 'message', 'text': text}),
        };
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    client.json('GET', '/_fedi3/chat/threads/t1', {
      'items': [
        message('m1', 'prima notizia', 1000),
        message('m2', 'seconda notizia', 2000),
      ],
      'next': null,
    });
    client.json('GET', '/_fedi3/chat/thread/search', {
      'items': [message('m2', 'seconda notizia', 2000)],
    });
    client
        .json('POST', '/_fedi3/chat/status', {'statuses': <String, dynamic>{}});
    client.json('POST', '/_fedi3/chat/reactions', {'items': <dynamic>[]});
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
      ChatThreadScreen(appState: app, threadId: 't1', title: 'Thread'),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byType(PopupMenuButton<Object>));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Search messages'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(TextField).first, 'seconda');
    await tester.pumpAndSettle();

    expect(find.text('seconda notizia'), findsOneWidget);
    expect(find.text('prima notizia'), findsNothing);
  });

  testWidgets('AW-09c chat forwards a message to another thread',
      (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    client.json('GET', '/_fedi3/chat/threads/t1', {
      'items': [
        {
          'message_id': 'm1',
          'thread_id': 't1',
          'sender_actor': 'https://fedi3.test/users/alice',
          'sender_device': 'dev',
          'created_at_ms': 1000,
          'edited_at_ms': null,
          'deleted': false,
          'body_json': jsonEncode({'op': 'message', 'text': 'da inoltrare'}),
        }
      ],
      'next': null,
    });
    client.json('GET', '/_fedi3/chat/threads', {
      'items': [
        {
          'thread_id': 't2',
          'kind': 'dm',
          'title': 'Destinazione',
          'created_at_ms': 1,
          'updated_at_ms': 2,
          'peer_usernames': ['bob'],
          'last_message_preview': null,
          'last_message_ms': null,
        }
      ],
      'next': null,
    });
    client
        .json('POST', '/_fedi3/chat/status', {'statuses': <String, dynamic>{}});
    client.json('POST', '/_fedi3/chat/reactions', {'items': <dynamic>[]});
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
      ChatThreadScreen(appState: app, threadId: 't1', title: 'Thread'),
    );
    await tester.pumpAndSettle();

    await tester.longPress(find.text('da inoltrare'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Forward'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Destinazione'));
    await tester.pumpAndSettle();

    final sends = client.requestsFor('POST', '/_fedi3/chat/send');
    expect(sends, hasLength(1));
    final index =
        client.requests.indexWhere((r) => r.url.path == '/_fedi3/chat/send');
    final payload =
        jsonDecode(client.requestBodies[index]) as Map<String, dynamic>;
    expect(payload['thread_id'], 't2');
    expect(payload['text'], 'da inoltrare');
  });

  testWidgets('AW-09d chat shows the pinned message banner', (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    client.json('GET', '/_fedi3/chat/threads/t1', {
      'items': <dynamic>[],
      'next': null,
    });
    client.json('GET', '/_fedi3/chat/thread/members', {
      'items': [
        {'actor_id': 'https://fedi3.test/users/alice', 'role': 'owner'}
      ]
    });
    client.json('GET', '/_fedi3/chat/thread/pin', {
      'pin': {
        'message_id': 'm1',
        'pinned_by': 'https://fedi3.test/users/alice',
        'pinned_at_ms': 1,
        'preview': 'messaggio importante',
      }
    });
    client
        .json('POST', '/_fedi3/chat/status', {'statuses': <String, dynamic>{}});
    client.json('POST', '/_fedi3/chat/reactions', {'items': <dynamic>[]});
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
      ChatThreadScreen(
        appState: app,
        threadId: 't1',
        title: 'Team',
        isGroup: true,
      ),
    );
    await tester.pumpAndSettle();

    expect(find.text('PINNED MESSAGE'), findsOneWidget);
    expect(find.text('messaggio importante'), findsOneWidget);
  });

  testWidgets('AW-09e global chat search lists membership-scoped hits',
      (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    client.json('GET', '/_fedi3/chat/search', {
      'items': [
        {
          'message_id': 'm1',
          'thread_id': 't1',
          'thread_kind': 'group',
          'thread_title': 'Team',
          'sender_actor': 'https://a.test/users/bob',
          'created_at_ms': 1000,
          'text': 'ciao a tutti',
        }
      ]
    });
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app = await _runningApp();
    await pumpScreen(tester, ChatSearchScreen(appState: app));
    await tester.pumpAndSettle();

    await tester.enterText(find.byType(TextField), 'ciao');
    await tester.pump(const Duration(milliseconds: 350));
    await tester.pumpAndSettle();

    expect(find.text('Team'), findsOneWidget);
    expect(find.textContaining('ciao a tutti'), findsOneWidget);
    expect(find.textContaining('@bob'), findsOneWidget);
  });

  testWidgets(
      'video/mp4 attachment keeps the inline tile with the play overlay',
      (tester) async {
    await setUpPumpEnv(tester);
    // The inline tile renders a first-frame poster through media_kit.
    MediaKit.ensureInitialized();
    final client = _attachmentClient(_attachmentMessage(
      attachmentId: 'v1',
      url: 'http://127.0.0.1:1/media/clip.mp4',
      mediaType: 'video/mp4',
      name: 'clip.mp4',
    ));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app = await _runningApp();
    await pumpScreen(
      tester,
      ChatThreadScreen(appState: app, threadId: 't1', title: 'Thread'),
    );
    await tester.pumpAndSettle();
    await tester.pump(const Duration(milliseconds: 400));

    expect(find.byIcon(Icons.play_circle_fill), findsOneWidget);
    expect(find.byIcon(Icons.insert_drive_file), findsNothing);
    expect(tester.widget<InlineMediaTile>(find.byType(InlineMediaTile)).muted,
        isFalse);
  });

  testWidgets('fullscreen opens the selected received video attachment',
      (tester) async {
    await setUpPumpEnv(tester);
    MediaKit.ensureInitialized();
    final message = _attachmentMessage(
      attachmentId: 'first',
      url: 'http://127.0.0.1:1/media/first.mp4',
      mediaType: 'video/mp4',
      name: 'first.mp4',
    );
    final body = jsonDecode(message['body_json'] as String) as Map;
    (body['attachments'] as List).add({
      'id': 'second',
      'url': 'http://127.0.0.1:1/media/second.mp4',
      'media_type': 'application/octet-stream',
      'name': 'second.mp4',
    });
    message['body_json'] = jsonEncode(body);
    CoreHttp.useTestClient(_attachmentClient(message));
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester,
        ChatThreadScreen(appState: app, threadId: 't1', title: 'Thread'));
    await tester.pumpAndSettle();
    expect(find.byIcon(Icons.play_circle_fill), findsNWidgets(2));
    await tester.tap(find.byIcon(Icons.open_in_full).last);
    await tester.pumpAndSettle();
    final viewer =
        tester.widget<MediaViewerScreen>(find.byType(MediaViewerScreen));
    expect(viewer.initialIndex, 1);
    expect(
        viewer.attachments[viewer.initialIndex].url, endsWith('/second.mp4'));
  });

  testWidgets('chat list shows the DM peer nickname instead of the @handle',
      (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    client.json('GET', '/_fedi3/chat/threads', {
      'items': [
        {
          'thread_id': 'dm1',
          'kind': 'dm',
          'title': null,
          'created_at_ms': 1,
          'updated_at_ms': 2,
          'last_message_ms': 2,
          'last_message_preview': 'ciao',
          'peer_usernames': ['bob'],
          'peer_actors': ['https://example.test/users/bob'],
        }
      ],
      'next': null,
    });
    client.json('GET', '/users/bob', {
      'type': 'Person',
      'id': 'https://example.test/users/bob',
      'preferredUsername': 'bob',
      'name': 'Bob Rossi',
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
    await pumpScreen(tester, ChatScreen(appState: app));
    await tester.pumpAndSettle();

    expect(find.text('Bob Rossi'), findsOneWidget);
    expect(find.text('@bob'), findsNothing);
  });

  testWidgets('tapping the DM header nickname opens the peer profile',
      (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    client.json('GET', '/_fedi3/chat/threads/t1', {
      'items': <dynamic>[],
      'next': null,
    });
    client.json('GET', '/_fedi3/chat/thread/members', {
      'items': [
        {
          'actor_id': 'https://example.test/users/bob',
          'role': 'member',
        }
      ],
    });
    client.json('GET', '/users/bob', {
      'type': 'Person',
      'id': 'https://example.test/users/bob',
      'preferredUsername': 'bob',
      'name': 'Bob Rossi',
    });
    client
        .json('POST', '/_fedi3/chat/status', {'statuses': <String, dynamic>{}});
    client.json('POST', '/_fedi3/chat/reactions', {'items': <dynamic>[]});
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
      ChatThreadScreen(appState: app, threadId: 't1', title: 'Thread'),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.text('Bob Rossi'));
    await tester.pumpAndSettle();

    expect(find.byType(ProfileScreen), findsOneWidget);
  });
}

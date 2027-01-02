/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/services/app_activity.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/state/chat_typing.dart';
import 'package:fedi3/ui/screens/chat_screen.dart';
import 'package:fedi3/ui/screens/chat_thread_screen.dart';
import 'package:fedi3/ui/widgets/chat/message_readers.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

/// Who is writing and who read a message.
void main() {
  const bob = 'https://fedi3.test/users/bob';
  const carol = 'https://fedi3.test/users/carol';
  const dave = 'https://fedi3.test/users/dave';

  late FakeHttpClient client;
  late AppState app;
  late String me;

  void stream(List<(String, String)> events) => client.route(
        'GET',
        '/_fedi3/stream',
        FakeHttpResponse(
          headers: const {'content-type': 'text/event-stream'},
          body: [
            for (final (type, thread) in events)
              'data: ${jsonEncode({
                    'kind': 'chat',
                    'ts_ms': 1,
                    'activity_type': type,
                    'activity_id': thread,
                  })}\n\n'
          ].join(),
        ),
      );

  void typing(List<String> actors) =>
      stream([for (final actor in actors) ('typing:$actor', 't1')]);

  Map<String, dynamic> message(String id, String sender, int at) => {
        'message_id': id,
        'thread_id': 't1',
        'sender_actor': sender,
        'sender_device': 'dev',
        'created_at_ms': at,
        'edited_at_ms': null,
        'deleted': false,
        'body_json': jsonEncode({'op': 'message', 'text': 'text of $id'}),
      };

  void members(List<String> actors) =>
      client.json('GET', '/_fedi3/chat/thread/members', {
        'items': [
          for (final actor in [me, ...actors])
            {'actor_id': actor, 'role': 'member'},
        ],
      });

  void statuses(Map<String, (String, int)> byActor) =>
      client.json('POST', '/_fedi3/chat/status', {
        'items': [
          for (final MapEntry(:key, :value) in byActor.entries)
            {
              'message_id': 'mine',
              'actor_id': key,
              'status': value.$1,
              'updated_at_ms': value.$2,
            },
        ],
      });

  Future<void> prepare(WidgetTester tester) async {
    await setUpPumpEnv(tester);
    client = FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    app = buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    final config = app.config!;
    me = '${config.publicBaseUrl}/users/${config.username}';
    client.json('GET', '/_fedi3/chat/threads/t1', {
      'items': [message('mine', me, 2000), message('hers', bob, 1000)],
      'next': null,
    });
    client.json('POST', '/_fedi3/chat/reactions', {'items': <dynamic>[]});
    statuses({});
    stream([]);
    members([bob]);
  }

  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 8; i++) {
      // The known ticks are read from a file.
      await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 5)));
      await tester.pump(const Duration(milliseconds: 50));
    }
  }

  /// The stream of the test ends at once: here it is opened again.
  Future<void> nextEvents(WidgetTester tester) async {
    for (var i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 500));
    }
    await settle(tester);
  }

  Future<void> open(WidgetTester tester, {bool group = false}) async {
    await pumpScreen(
      tester,
      ChatThreadScreen(
          appState: app, threadId: 't1', title: 'Chat', isGroup: group),
    );
    await settle(tester);
  }

  int sent(String path) => client.requestsFor('POST', path).length;

  testWidgets('an open chat shows what came while the core was away',
      (tester) async {
    await prepare(tester);
    await open(tester);
    expect(find.text('text of hers'), findsOneWidget);

    // No event tells about it: nothing was connected when it came.
    client.json('GET', '/_fedi3/chat/threads/t1', {
      'items': [message('missed', bob, 3000), message('hers', bob, 1000)],
      'next': null,
    });
    await nextEvents(tester);
    expect(find.text('text of missed'), findsOneWidget);
  });

  testWidgets('a direct chat says that the other writes, for a while',
      (tester) async {
    await prepare(tester);
    typing([bob]);
    await open(tester);
    expect(find.text('typing…'), findsOneWidget);

    stream([]);
    await tester.pump(ChatTyping.shown);
    await tester.pump();
    expect(find.text('typing…'), findsNothing);
  });

  testWidgets('a group says who writes, or that several do', (tester) async {
    await prepare(tester);
    members([bob, carol, dave]);
    typing([bob]);
    await open(tester, group: true);
    expect(find.text('bob is typing…'), findsOneWidget);

    typing([bob, carol]);
    await nextEvents(tester);
    expect(find.text('bob and carol are typing…'), findsOneWidget);

    typing([bob, carol, dave]);
    await nextEvents(tester);
    expect(find.text('Several people are typing…'), findsOneWidget);

    // The message is there: nobody writes it any more.
    stream([('message', 't1')]);
    await nextEvents(tester);
    expect(find.textContaining('typing…'), findsNothing);
  });

  testWidgets('the list of chats says it in place of the last message',
      (tester) async {
    await prepare(tester);
    client.json('GET', '/_fedi3/chat/threads', {
      'items': [
        {
          'thread_id': 't1',
          'kind': 'group',
          'title': 'Trip',
          'created_at_ms': 1,
          'updated_at_ms': 2,
          'last_message_ms': 2,
          'last_message_preview': 'see you there',
        },
      ],
      'next': null,
    });
    await pumpScreen(tester, ChatScreen(appState: app));
    await settle(tester);
    expect(find.text('see you there'), findsOneWidget);

    typing([carol]);
    await nextEvents(tester);
    expect(find.text('carol is typing…'), findsOneWidget);
    expect(find.text('see you there'), findsNothing);
  });

  testWidgets('writing is told at the first letter and not at every one',
      (tester) async {
    await prepare(tester);
    await open(tester);
    const path = '/_fedi3/chat/typing';
    final field = find.byType(TextField).last;
    await tester.enterText(field, 'h');
    await tester.pump();
    expect(sent(path), 1);
    await tester.enterText(field, 'he');
    await tester.enterText(field, 'hel');
    await tester.pump();
    expect(sent(path), 1);
    // Deleted: nothing is being written.
    await tester.enterText(field, '');
    await tester.pump();
    expect(sent(path), 1);
  });

  testWidgets('a group tells who read a message and who did not',
      (tester) async {
    await prepare(tester);
    members([bob, carol, dave]);
    final at = DateTime.now().millisecondsSinceEpoch;
    statuses({
      me: ('seen', at),
      bob: ('seen', at),
      carol: ('seen', at - 1000),
      dave: ('delivered', at),
    });
    await open(tester, group: true);
    expect(find.byTooltip('Seen by 2 people'), findsOneWidget);

    await tester.longPress(find.text('text of mine'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Seen by 2 people'));
    await tester.pumpAndSettle();
    final sheet = find.byType(MessageReadersSheet);
    expect(sheet, findsOneWidget);
    double top(String text) => tester
        .getTopLeft(find.descendant(of: sheet, matching: find.text(text)).first)
        .dy;
    expect(top('carol'), lessThan(top('bob')));
    expect(top('bob'), lessThan(top('Not seen yet')));
    expect(top('Not seen yet'), lessThan(top('dave')));
    expect(find.textContaining('Today, '), findsNWidgets(2));
    expect(find.text('Delivered'), findsOneWidget);
  });

  testWidgets('a direct chat tells when a message was read', (tester) async {
    await prepare(tester);
    statuses({bob: ('seen', DateTime.now().millisecondsSinceEpoch)});
    await open(tester);
    await tester.longPress(find.text('text of mine'));
    await tester.pumpAndSettle();
    expect(find.textContaining('Seen: Today, '), findsOneWidget);
  });

  testWidgets('a chat that nobody can see does not count as read',
      (tester) async {
    await prepare(tester);
    const path = '/_fedi3/chat/seen';
    final hidden = ValueNotifier(true);
    addTearDown(hidden.dispose);
    await pumpScreen(
      tester,
      ValueListenableBuilder(
        valueListenable: hidden,
        builder: (_, value, child) =>
            TickerMode(enabled: !value, child: child!),
        child: ChatThreadScreen(appState: app, threadId: 't1', title: 'Chat'),
      ),
    );
    await settle(tester);
    expect(find.text('text of hers'), findsOneWidget);
    expect(sent(path), 0);

    hidden.value = false;
    await settle(tester);
    expect(sent(path), 1);
  });

  testWidgets('a window behind others does not read the messages',
      (tester) async {
    await prepare(tester);
    const path = '/_fedi3/chat/seen';
    addTearDown(() {
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      AppActivity.foreground = true;
    });
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    await open(tester);
    expect(sent(path), 0);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await settle(tester);
    expect(sent(path), 1);
  }, variant: TargetPlatformVariant.only(TargetPlatform.linux));
}

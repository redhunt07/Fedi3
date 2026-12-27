/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/chat_models.dart';
import 'package:fedi3/ui/screens/chat_screen.dart';
import 'package:fedi3/ui/screens/chat_thread_screen.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

Map<String, dynamic> _thread(String id, String title) => {
      'thread_id': id,
      'kind': 'group',
      'title': title,
      'created_at_ms': 1000,
      'updated_at_ms': 2000,
      'last_message_ms': 2000,
      'last_message_preview': 'hello from $title',
    };

Future<void> _pumpChat(WidgetTester tester, Size size) async {
  await setUpPumpEnv(tester);
  await tester.binding.setSurfaceSize(size);
  addTearDown(() => tester.binding.setSurfaceSize(null));
  final client = FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
  client.json('GET', '/_fedi3/chat/threads', {
    'items': [_thread('t1', 'Alpha group'), _thread('t2', 'Beta group')],
    'next': null,
  });
  client.json(
      'GET', '/_fedi3/chat/threads/t1', {'items': <dynamic>[], 'next': null});
  CoreHttp.useTestClient(client);
  addTearDown(CoreHttp.reset);
  final app =
      buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
  await app.startCore();
  await pumpScreen(tester, ChatScreen(appState: app));
  await tester.pumpAndSettle();
}

void main() {
  testWidgets('wide windows open the conversation next to the list',
      (tester) async {
    await _pumpChat(tester, const Size(1200, 800));
    expect(find.text('Select a conversation to read it here.'), findsOneWidget);
    // The list keeps readable titles instead of collapsing to a sliver.
    expect(tester.getSize(find.text('Alpha group')).width, greaterThan(80));
    await tester.runAsync(() async {
      await tester.tap(find.text('Alpha group'));
      for (var i = 0; i < 50; i++) {
        await Future<void>.delayed(const Duration(milliseconds: 10));
        await tester.pump();
        if (find.byType(ChatThreadScreen).evaluate().isNotEmpty) break;
      }
    });
    await tester.pump();
    expect(find.byType(ChatThreadScreen), findsOneWidget);
    // Still one page: the list stays visible beside the conversation.
    expect(find.text('Beta group'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('leaving a group from the embedded pane keeps the shell',
      (tester) async {
    // Regression: the conversation is embedded in the pane, not pushed as a
    // route, so popping on leave/delete tore down the shell and left a black
    // screen. It must clear the selection instead.
    await _pumpChat(tester, const Size(1200, 800));
    await tester.runAsync(() async {
      await tester.tap(find.text('Alpha group'));
      for (var i = 0; i < 50; i++) {
        await Future<void>.delayed(const Duration(milliseconds: 10));
        await tester.pump();
        if (find.byType(ChatThreadScreen).evaluate().isNotEmpty) break;
      }
    });
    await tester.pumpAndSettle();
    expect(find.byType(ChatThreadScreen), findsOneWidget);

    await tester.tap(find.byTooltip('Actions'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Leave group').last);
    await tester.pumpAndSettle();
    // Confirm in the dialog.
    await tester.runAsync(() async {
      await tester.tap(find.widgetWithText(FilledButton, 'Leave group'));
      for (var i = 0; i < 50; i++) {
        await Future<void>.delayed(const Duration(milliseconds: 10));
        await tester.pump();
        if (find.byType(ChatThreadScreen).evaluate().isEmpty) break;
      }
    });
    await tester.pumpAndSettle();

    // The shell survived: the chat list is still here and the detail pane fell
    // back to its empty state. No black screen.
    expect(find.byType(ChatScreen), findsOneWidget);
    expect(find.byType(ChatThreadScreen), findsNothing);
    expect(find.text('Select a conversation to read it here.'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('phones keep the list as a full page', (tester) async {
    await _pumpChat(tester, const Size(390, 844));
    expect(find.text('Select a conversation to read it here.'), findsNothing);
    expect(find.byType(FloatingActionButton), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  test('the core says which change to a group the last message is about', () {
    final thread = ChatThreadItem.fromJson(const {
      'thread_id': 'g',
      'kind': 'group',
      'created_at_ms': 1,
      'updated_at_ms': 2,
      'last_message_preview': 'Group created',
      'last_message_action': 'create_group',
    });
    expect(thread.lastMessageAction, 'create_group');
  });
}

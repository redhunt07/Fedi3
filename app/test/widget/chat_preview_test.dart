/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/l10n/gen/app_localizations_en.dart';
import 'package:fedi3/model/chat_models.dart';
import 'package:fedi3/ui/screens/chat_screen.dart';
import 'package:fedi3/ui/utils/chat_preview.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

Map<String, dynamic> _thread(String id, Map<String, dynamic> last) => {
      'thread_id': id,
      'kind': 'group',
      'title': 'Chat $id',
      'created_at_ms': 1000,
      'updated_at_ms': 2000,
      'last_message_ms': 2000,
      'last_message_preview': '',
      ...last,
    };

Map<String, dynamic> _files(List<Map<String, dynamic>> files) =>
    {'last_message_attachments': files};

void main() {
  test('every kind of message has words in the list', () {
    String? preview(Map<String, dynamic> last) => chatThreadPreview(
        AppLocalizationsEn(), ChatThreadItem.fromJson(_thread('t', last)));

    final cases = <String, Map<String, dynamic>>{
      'GIF': _files([
        {'mediaType': 'image/gif', 'name': 'gif-1.gif'}
      ]),
      'Photo': _files([
        {'mediaType': 'image/jpeg', 'name': 'a.jpg'}
      ]),
      'Video': _files([
        {'mediaType': 'video/mp4'}
      ]),
      'Audio': _files([
        {'mediaType': 'audio/mpeg'}
      ]),
      'Audio note': _files([
        {'mediaType': 'audio/mp4', 'note': true}
      ]),
      'Video message': _files([
        {'mediaType': 'video/mp4', 'note': true}
      ]),
      'report.pdf': _files([
        {'mediaType': 'application/pdf', 'name': 'report.pdf'}
      ]),
      'Attachment': _files([
        {'mediaType': 'application/octet-stream'}
      ]),
      '2 attachments': _files([
        {'mediaType': 'image/png'},
        {'mediaType': 'video/mp4'}
      ]),
      '😀': {'last_message_preview': '😀'},
      'Look': {
        'last_message_preview': 'Look',
        ..._files([
          {'mediaType': 'image/png'}
        ]),
      },
      'Message deleted': {
        'last_message_preview': null,
        'last_message_deleted': true,
      },
      'Group created': {
        'last_message_preview': 'x',
        'last_message_action': 'create_group',
      },
    };
    cases.forEach((words, last) => expect(preview(last), words));
    expect(preview({'last_message_ms': null}), isNull);
  });

  testWidgets('the list names a GIF and draws custom emoji', (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    client.json('GET', '/_fedi3/chat/threads', {
      'items': [
        _thread(
            'gif',
            _files([
              {'mediaType': 'image/gif', 'name': 'gif-1.gif'}
            ])),
        _thread('emoji', {
          'last_message_preview': 'hi :cat:',
          'last_message_emojis': [
            {'name': ':cat:', 'url': 'https://example.test/cat.png'}
          ],
        }),
        _thread('empty', {'last_message_ms': null}),
      ],
      'next': null,
    });
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, ChatScreen(appState: app));
    await tester.pump(const Duration(milliseconds: 100));

    expect(find.text('GIF'), findsOneWidget);
    expect(find.byIcon(Icons.gif_box_outlined), findsOneWidget);
    // Only the chat without any message says so.
    expect(find.text('No messages'), findsOneWidget);
    expect(
      find.byWidgetPredicate((w) =>
          w is Image &&
          switch (w.image) {
            ResizeImage(imageProvider: NetworkImage(:final url)) =>
              url == 'https://example.test/cat.png',
            _ => false,
          }),
      findsOneWidget,
    );
  });

  testWidgets('a message sent from another device is not unread',
      (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    client.json('GET', '/_fedi3/chat/threads', {
      'items': [
        _thread('mine', {
          'last_message_preview': 'from my phone',
          'last_message_sender': 'https://example.test/users/alice',
        }),
        _thread('theirs', {
          'last_message_preview': 'from bob',
          'last_message_sender': 'https://example.test/users/bob',
        }),
      ],
      'next': null,
    });
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, ChatScreen(appState: app));
    await tester.pump(const Duration(milliseconds: 100));

    expect(app.unreadChats, 1);
    FontWeight? weight(String text) =>
        tester.widget<Text>(find.text(text)).style?.fontWeight;
    expect(weight('You: from my phone'), FontWeight.w400);
    expect(weight('bob: from bob'), FontWeight.w500);
  });
}

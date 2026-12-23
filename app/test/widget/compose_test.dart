/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/ui/screens/compose_screen.dart';
import 'package:fedi3/ui/widgets/media_caption_field.dart';
import 'package:file_selector_platform_interface/file_selector_platform_interface.dart';
import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_core.dart';
import '../support/fake_file_picker.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

Future<AppState> _runningApp() async {
  final app =
      buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
  await app.startCore();
  return app;
}

void main() {
  testWidgets('AW-06 compose button is disabled while the text is empty',
      (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app = await _runningApp();
    await pumpScreen(tester, ComposeScreen(appState: app));
    await tester.pumpAndSettle();

    final postButton = find.widgetWithText(FilledButton, 'Post');
    expect(postButton, findsOneWidget);
    expect(tester.widget<FilledButton>(postButton).onPressed, isNull);

    await tester.enterText(find.byType(TextField).first, 'hello');
    await tester.pump();
    expect(tester.widget<FilledButton>(postButton).onPressed, isNotNull);
  });

  testWidgets('AW-07 compose sends escaped HTML content to the outbox',
      (tester) async {
    await setUpPumpEnv(tester);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app = await _runningApp();
    await pumpScreen(tester, ComposeScreen(appState: app));
    await tester.pumpAndSettle();

    await tester.enterText(find.byType(TextField).first, '1 < 2 & 3');
    await tester.pump();
    await tester.tap(find.widgetWithText(FilledButton, 'Post'));
    // The progress bar runs until the draft is removed from the disk.
    for (var i = 0; i < 10; i++) {
      await tester.pump(const Duration(milliseconds: 20));
    }

    final outbox = client.requestsFor('POST', '/users/alice/outbox');
    expect(outbox, hasLength(1));
    final payload =
        jsonDecode(client.requestBodies.last) as Map<String, dynamic>;
    final content =
        (payload['object'] as Map<String, dynamic>)['content'] as String;
    // D4/H-62: content is always HTML, escaped even without MFM markers.
    expect(content, startsWith('<p>'));
    expect(content, contains('&lt;'));
    expect(content, contains('&amp;'));
    expect(content, isNot(contains('< 2')));
  });

  testWidgets('captions follow their media when the order changes',
      (tester) async {
    await setUpPumpEnv(tester);
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(900, 1400);
    addTearDown(tester.view.reset);
    final originalPicker = FileSelectorPlatform.instance;
    FileSelectorPlatform.instance = FakeFilePicker([
      XFile.fromData(Uint8List.fromList([1]), path: '/one.png'),
      XFile.fromData(Uint8List.fromList([2]), path: '/two.png'),
    ]);
    addTearDown(() => FileSelectorPlatform.instance = originalPicker);
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    var uploads = 0;
    client.handler = (request) => request.url.path.endsWith('/media')
        ? FakeHttpResponse(body: jsonEncode({'id': 'media-${++uploads}'}))
        : FakeHttpResponse();
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    final app = await _runningApp();
    await pumpScreen(tester, ComposeScreen(appState: app));
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(TextField).first, 'two photos');
    await tester.tap(find.byTooltip('Attach media'));
    await tester.pumpAndSettle();
    final captions = find.byType(MediaCaptionField);
    expect(captions, findsNWidgets(2));
    await tester.enterText(captions.first, 'Sunrise on the lake');
    await tester.tap(find.byTooltip('Move down').first);
    await tester.pumpAndSettle();
    expect(
        find.descendant(
            of: captions.last, matching: find.text('Sunrise on the lake')),
        findsOneWidget);
    await tester.tap(find.widgetWithText(FilledButton, 'Post'));
    // The progress bar runs until the draft is removed from the disk.
    for (var i = 0; i < 10; i++) {
      await tester.pump(const Duration(milliseconds: 20));
    }

    final payload = jsonDecode(client.lastBody) as Map<String, dynamic>;
    expect((payload['object'] as Map)['attachment'], [
      'media-1',
      {'fedi3MediaId': 'media-2', 'name': 'Sunrise on the lake'},
    ]);
  });

  testWidgets('the audience and the formatting are chosen from the page',
      (tester) async {
    await setUpPumpEnv(tester);
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(400, 860);
    addTearDown(tester.view.reset);
    CoreHttp.useTestClient(
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}')));
    addTearDown(CoreHttp.reset);
    final app = await _runningApp();
    await pumpScreen(tester, ComposeScreen(appState: app));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Public'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Followers only'));
    await tester.pumpAndSettle();
    expect(find.text('Public'), findsNothing);
    expect(find.text('Followers only'), findsOneWidget);

    await tester.enterText(find.byType(TextField).first, 'hello');
    await tester.pump();
    final text = tester.widget<TextField>(find.byType(TextField).first);
    text.controller!.selection =
        const TextSelection(baseOffset: 0, extentOffset: 5);
    expect(find.byTooltip('Bold'), findsNothing);
    await tester.tap(find.byTooltip('Text formatting'));
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Bold'));
    await tester.pump(const Duration(seconds: 1));
    expect(text.controller!.text, '**hello**');
    await tester.pumpWidget(const SizedBox());
  });
}

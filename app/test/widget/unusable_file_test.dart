/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:io';

import 'package:fedi3/core/core_api.dart';
import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/services/android_file_picker.dart';
import 'package:fedi3/services/media_upload_service.dart';
import 'package:fedi3/ui/screens/profile_edit_screen.dart';
import 'package:fedi3/ui/widgets/file_reading_bar.dart';
import 'package:fedi3/ui/widgets/reply_composer.dart';
import 'package:file_selector_platform_interface/file_selector_platform_interface.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

const _unsupported = 'This file cannot be used: its format is not supported, '
    'or it is damaged.';
const _unreadable = 'This file could not be read. If it is on a cloud drive, '
    'check the connection or download it to this device first.';

final _png = base64Decode(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==');

void main() {
  late Directory temp;
  late FakeHttpClient client;

  /// What `FilePicker.kt` answers.
  late List<Map<String, String?>> chosen;
  late MethodCall asked;

  Map<String, String?> file(String name, List<int> bytes) {
    final file = File('${temp.path}/$name')..writeAsBytesSync(bytes);
    return {'path': file.path, 'name': name, 'mimeType': 'image/png'};
  }

  Map<String, String?> failed(String name, {String error = 'unreadable'}) =>
      {'name': name, 'error': error, 'detail': 'NetworkOnMainThreadException'};

  setUp(() {
    final messenger =
        TestWidgetsFlutterBinding.ensureInitialized().defaultBinaryMessenger;
    temp = Directory.systemTemp.createTempSync('fedi3-file');
    client = FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
    client.json('POST', '/users/alice/media',
        {'id': 'm1', 'url': 'https://fedi3.test/m1', 'mediaType': 'image/png'});
    CoreHttp.useTestClient(client);
    final original = FileSelectorPlatform.instance;
    FileSelectorPlatform.instance = AndroidFilePicker();
    messenger.setMockMethodCallHandler(AndroidFilePicker.channel, (call) async {
      asked = call;
      return chosen;
    });
    addTearDown(() {
      messenger.setMockMethodCallHandler(AndroidFilePicker.channel, null);
      FileSelectorPlatform.instance = original;
      CoreHttp.reset();
      temp.deleteSync(recursive: true);
    });
  });

  Future<void> pickAvatar(WidgetTester tester) async {
    await setUpPumpEnv(tester);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, ProfileEditScreen(appState: app));
    await tester.pumpAndSettle();
    await tester.tap(find.bySemanticsLabel('Avatar').first);
    // Files and pictures are read outside the fake clock.
    for (var i = 0; i < 10; i++) {
      await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pump(const Duration(milliseconds: 100));
    }
  }

  testWidgets('a picture that a cloud drive cannot give is an error',
      (tester) async {
    chosen = [failed('me.jpg')];
    await pickAvatar(tester);
    expect(find.text(_unreadable), findsOneWidget);
    expect(client.requestsFor('POST', '/users/alice/media'), isEmpty);
    expect((asked.arguments as Map)['multiple'], false);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('only a picture becomes the avatar', (tester) async {
    chosen = [file('me.png', utf8.encode('not a picture at all'))];
    await pickAvatar(tester);
    expect(find.text(_unsupported), findsOneWidget);
    expect(client.requestsFor('POST', '/users/alice/media'), isEmpty);
    expect(tester.takeException(), isNull);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a good picture is uploaded', (tester) async {
    chosen = [file('me.png', _png)];
    await pickAvatar(tester);
    expect(find.text(_unsupported), findsNothing);
    expect(client.requestsFor('POST', '/users/alice/media'), hasLength(1));
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a reply keeps the files that could be read', (tester) async {
    await setUpPumpEnv(tester);
    chosen = [failed('huge.mp4', error: 'tooLarge'), file('ok.png', _png)];
    await pumpScreen(
        tester,
        Scaffold(
          body: ReplyComposer(
            api: CoreApi(config: buildTestConfig()),
            inReplyTo: 'https://other.test/notes/parent',
            replyToActor: 'https://other.test/users/bob',
            onSent: () {},
            onCancel: () {},
          ),
        ));
    await tester.tap(find.byTooltip('Attach media'));
    for (var i = 0; i < 5; i++) {
      await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pump(const Duration(milliseconds: 100));
    }
    expect(find.text('ok.png'), findsOneWidget);
    expect(find.text('This file is too large.'), findsOneWidget);
  });

  testWidgets('a format the core refuses is said in words', (tester) async {
    client.route('POST', '/users/alice/media',
        FakeHttpResponse(statusCode: 415, body: 'image codec failed: Tiff'));
    await expectLater(
        MediaUploadService.upload(CoreApi(config: buildTestConfig()),
            bytes: Uint8List(4), filename: 'scan.tiff'),
        throwsA(isA<UnsupportedMediaException>()));
  });

  testWidgets('a notice is shown while the file is downloaded', (tester) async {
    await setUpPumpEnv(tester);
    await pumpScreen(tester, const FileReadingBar());
    expect(find.text('Opening the file…'), findsNothing);
    AndroidFilePicker.reading.value = true;
    await tester.pump();
    expect(find.text('Opening the file…'), findsOneWidget);
    chosen = [];
    expect(await FileSelectorPlatform.instance.openFile(), isNull);
    await tester.pump();
    expect(find.text('Opening the file…'), findsNothing);
  });
}

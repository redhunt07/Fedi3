/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:fedi3/core/core_api.dart';
import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/ui_prefs.dart';
import 'package:fedi3/services/media_upload_service.dart';
import 'package:fedi3/services/photo_converter.dart';
import 'package:fedi3/services/video_compressor.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_http.dart';
import '../support/test_config.dart';

void main() {
  final messenger =
      TestWidgetsFlutterBinding.ensureInitialized().defaultBinaryMessenger;
  const paths = MethodChannel('plugins.flutter.io/path_provider');
  late Directory temp;
  late FakeHttpClient client;
  late List<Map<Object?, Object?>> calls;

  /// What the phone answers; it may write the output file.
  late Future<bool> Function(String output) phone;

  setUp(() {
    debugDefaultTargetPlatformOverride = TargetPlatform.android;
    temp = Directory.systemTemp.createTempSync('fedi3-test');
    calls = [];
    messenger.setMockMethodCallHandler(paths, (_) async => temp.path);
    messenger.setMockMethodCallHandler(VideoCompressor.channel, (call) {
      final arguments = call.arguments as Map<Object?, Object?>;
      calls.add(arguments);
      return phone(arguments['output']! as String);
    });
    client = FakeHttpClient();
    client.json('POST', '/users/alice/media', {'id': ''});
    CoreHttp.useTestClient(client);
  });

  tearDown(() {
    debugDefaultTargetPlatformOverride = null;
    MediaUploadService.quality = MediaQuality.standard;
    messenger.setMockMethodCallHandler(paths, null);
    messenger.setMockMethodCallHandler(VideoCompressor.channel, null);
    messenger.setMockMethodCallHandler(PhotoConverter.channel, null);
    CoreHttp.reset();
    temp.deleteSync(recursive: true);
  });

  Future<void> upload(int size, String name) =>
      MediaUploadService.upload(CoreApi(config: buildTestConfig()),
          bytes: Uint8List(size), filename: name);

  test('a video is converted before the upload', () async {
    phone = (output) async {
      expect(VideoCompressor.progress.value, 0);
      File(output).writeAsBytesSync([1, 2, 3]);
      return true;
    };
    await upload(MediaUploadService.maxBytes * 2, 'mare.MOV');
    expect(client.lastHeader('X-Filename'), 'mare.mp4');
    expect(client.lastHeader('Content-Type'), 'video/mp4');
    expect(client.lastBody.length, 3);
    expect(calls.single['shortSide'], 720);
    expect(calls.single['maxBytes'], MediaUploadService.maxBytes);
    expect(VideoCompressor.progress.value, isNull);
    expect(temp.listSync(), isEmpty);

    MediaUploadService.quality = MediaQuality.high;
    await upload(1, 'mare.mp4');
    expect(calls.last['shortSide'], 1080);
  });

  test('the original is sent when it is light or cannot be converted',
      () async {
    phone = (_) async => false;
    await upload(5, 'a.webm');
    expect(client.lastHeader('X-Filename'), 'a.webm');
    phone = (_) => throw PlatformException(code: 'failed');
    await upload(6, 'b.mov');
    expect(client.lastHeader('X-Filename'), 'b.mov');
    expect(client.lastBody.length, 6);
    expect(temp.listSync(), isEmpty);
  });

  test('HEIC and AVIF photos are converted when the phone can', () async {
    final heic = Uint8List.fromList([0, 0, 0, 24, ...'ftypheic'.codeUnits, 0]);
    final edges = <int>[];
    Uint8List? jpeg = Uint8List.fromList([0xff, 0xd8]);
    messenger.setMockMethodCallHandler(PhotoConverter.channel, (call) async {
      edges.add((call.arguments as Map)['maxEdge'] as int);
      return jpeg;
    });
    Future<void> send(String name) =>
        MediaUploadService.upload(CoreApi(config: buildTestConfig()),
            bytes: heic, filename: name);

    await send('IMG_1.HEIC');
    expect(client.lastHeader('X-Filename'), 'IMG_1.jpg');
    expect(client.lastHeader('Content-Type'), 'image/jpeg');
    expect(client.lastHeader('X-Fedi3-Quality'), 'standard');
    expect(client.lastBody.length, 2);

    MediaUploadService.quality = MediaQuality.high;
    jpeg = null;
    await send('IMG_1.HEIC');
    expect(client.lastHeader('X-Filename'), 'IMG_1.HEIC');
    expect(client.lastHeader('X-Fedi3-Quality'), 'high');
    expect(client.lastBody.length, heic.length);
    expect(edges, [2048, 4096]);

    // An MP4 starts in the same way.
    expect(
        PhotoConverter.handles(
            Uint8List.fromList([0, 0, 0, 24, ...'ftypisom'.codeUnits])),
        isFalse);
  });

  test('Windows sends the original when it cannot convert', () async {
    // The function is only in the executable of the app.
    debugDefaultTargetPlatformOverride = TargetPlatform.windows;
    await upload(7, 'a.mov');
    expect(client.lastHeader('X-Filename'), 'a.mov');
    expect(client.lastBody.length, 7);
    expect(VideoCompressor.progress.value, isNull);
    expect(calls, isEmpty);
    expect(temp.listSync(), isEmpty);
  });

  test('a file that stays too large is not sent', () async {
    phone = (_) => throw PlatformException(code: 'too_long');
    for (final name in ['a.mp4', 'a.zip']) {
      await expectLater(upload(MediaUploadService.maxBytes + 1, name),
          throwsA(isA<MediaTooLargeException>()));
    }
    expect(client.requests, isEmpty);
    expect(calls, hasLength(1));
  });
}

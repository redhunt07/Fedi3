/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:typed_data';

import 'package:fedi3/services/media_upload_service.dart';
import 'package:fedi3/ui/widgets/network_picture.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

/// Two frames of one pixel, red and blue, a tenth of a second each, forever.
final _gif = base64Decode(
    'R0lGODlhAQABAIEAAP8AAAAAAAAAAAAAACH/C05FVFNDQVBFMi4wAwEAAAAh+QQACgAAACwAAAAAAQABAAAIBAABBAQAIfkEAQoAAQAsAAAAAAEAAQCBAAD/AAAAAAAAAAAACAQAAQQEADs=');

void main() {
  Future<int> frames(WidgetTester tester, ImageProvider image) async {
    var seen = 0;
    final stream = image.resolve(ImageConfiguration.empty);
    final listener = ImageStreamListener((info, _) {
      seen++;
      info.dispose();
    });
    stream.addListener(listener);
    for (var i = 0; i < 12; i++) {
      await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 5)));
      await tester.pump(const Duration(milliseconds: 120));
    }
    stream.removeListener(listener);
    return seen;
  }

  testWidgets('an animation moves, and its first frame stands still',
      (tester) async {
    expect(await frames(tester, MemoryImage(_gif)), greaterThan(2));
    expect(await frames(tester, FirstFrame(MemoryImage(_gif))), 1);
    expect(
        await frames(
            tester, FirstFrame(ResizeImage(MemoryImage(_gif), width: 1))),
        1);
  });

  testWidgets('only an animation has the lower limit', (tester) async {
    Uint8List padded(List<int> bytes) =>
        Uint8List(MediaUploadService.maxAnimationBytes + 1)..setAll(0, bytes);
    await tester.runAsync(() async {
      await MediaUploadService.checkAnimation(_gif);
      await expectLater(MediaUploadService.checkAnimation(padded(_gif)),
          throwsA(isA<AnimationTooLargeException>()));
      await MediaUploadService.checkAnimation(padded([1, 2, 3]));
    });
  });
}

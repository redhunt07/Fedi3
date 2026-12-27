/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

@TestOn('linux')
library;

import 'dart:io';

import 'package:fedi3/services/mpv_video_converter.dart';
import 'package:flutter_test/flutter_test.dart';

/// Runs the real libmpv, which the app needs on Linux anyway.
void main() {
  late Directory dir;
  final percents = <int>[];

  setUp(() {
    dir = Directory.systemTemp.createTempSync('fedi3-mpv');
    percents.clear();
  });
  tearDown(() => dir.deleteSync(recursive: true));

  Future<bool> convert(String input, String output,
          {int maxBytes = 20 << 20, int shortSide = 120}) =>
      MpvVideoConverter.convert(
        input: input,
        output: output,
        shortSide: shortSide,
        bitrate: 2500000,
        maxBytes: maxBytes,
        onProgress: percents.add,
      );

  test('a WebM becomes a small MP4 that is not converted again', () async {
    // 161x240, 50 frames per second, VP8 and Vorbis.
    const source = 'test/fixtures/portrait_50fps.webm';
    final output = '${dir.path}/out.mp4';
    expect(await convert(source, output), isTrue);

    final bytes = File(output).readAsBytesSync();
    final text = String.fromCharCodes(bytes);
    expect(text.startsWith('ftyp', 4), isTrue);
    for (final box in ['avc1', 'mp4a']) {
      expect(text, contains(box));
    }
    // The index comes first, so that playback starts during the download.
    expect(text.indexOf('moov'), lessThan(text.indexOf('mdat')));
    // Width and height follow 'avc1' in the sample description.
    final entry = bytes.buffer.asByteData(text.indexOf('avc1', 100) + 4);
    expect((entry.getUint16(24), entry.getUint16(26)), (120, 178));
    expect(percents.every((p) => p >= 0 && p <= 100), isTrue);

    expect(await convert(output, '${dir.path}/again.mp4'), isFalse);
    // Too long for the limit at a watchable quality.
    expect(await convert(source, '${dir.path}/long.mp4', maxBytes: 50000),
        isFalse);
  });

  test('a file that is not a video is left alone', () async {
    final input = File('${dir.path}/text.mp4')..writeAsStringSync('ciao');
    expect(await convert(input.path, '${dir.path}/out.mp4'), isFalse);
    expect(File('${dir.path}/out.mp4').existsSync(), isFalse);
  });
}

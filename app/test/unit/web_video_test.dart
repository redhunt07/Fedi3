/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter_test/flutter_test.dart';
import 'package:fedi3/services/link_preview_repository.dart';

void main() {
  group('LinkPreviewRepository direct video URLs', () {
    test('keeps the URL as the stream without downloading it', () async {
      final preview = await LinkPreviewRepository.instance
          .get('https://cdn.example/clips/demo.mp4');
      expect(preview, isNotNull);
      expect(preview!.videoUrl, 'https://cdn.example/clips/demo.mp4');
      expect(preview.title, 'demo.mp4');
      expect(preview.siteName, 'cdn.example');
    });

    test('recognises webm and HLS manifests', () async {
      for (final url in [
        'https://cdn.example/clip.webm',
        'https://cdn.example/live/index.m3u8',
      ]) {
        final preview = await LinkPreviewRepository.instance.get(url);
        expect(preview?.videoUrl, url);
      }
    });
  });
}

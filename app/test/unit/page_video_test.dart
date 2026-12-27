/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/utils/page_video.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  final base = Uri.parse('https://example.org/news/1');
  String? find(String html) => videoInPage(html,
      resolve: (raw) => raw.isEmpty ? null : base.resolve(raw).toString());

  test('subtitles, web players, sounds and pictures are not videos', () {
    for (final html in [
      '<script>{"contentUrl":"https://example.org/subtitles.vtt"}</script>',
      '<meta property="og:video" content="https://example.org/embed/1">'
          '<meta property="og:video:type" content="text/html">',
      '<meta property="og:video" content="https://example.org/embed/1">',
      '<audio><source src="/a.mp3" type="audio/mpeg"></audio>',
    ]) {
      expect(find(html), isNull, reason: html);
    }
  });

  test('a later address is used when the first is not a video', () {
    expect(
      find('<meta content="https://example.org/embed/1" property="og:video">'
          '<script>{"contentUrl":"https:\\/\\/example.org\\/a.vtt"},'
          '{"contentUrl":"https:\\/\\/example.org\\/a.mp4"}</script>'),
      'https://example.org/a.mp4',
    );
  });

  test('the declared type is enough', () {
    expect(
      find('<meta property="og:video" content="/get?id=1&amp;q=hd">'
          '<meta property="og:video:type" content="video/mp4">'),
      'https://example.org/get?id=1&q=hd',
    );
    expect(find('<video class="x" src="/stream/1"></video>'),
        'https://example.org/stream/1');
    expect(
        find('<video><source type="application/x-mpegURL" src="/l"></video>'),
        'https://example.org/l');
  });
}

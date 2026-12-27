/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:fedi3/services/hls_seek.dart';
import 'package:flutter_test/flutter_test.dart';

const _master = '''
#EXTM3U
#EXT-X-VERSION:3
#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID="subtitles",NAME="Welsh",URI="cy.m3u8"
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="sound",NAME="Sound",URI="0.m3u8"

#EXT-X-STREAM-INF:BANDWIDTH=9,RESOLUTION=854x480,CODECS="avc1.64001f,mp4a.40.2",AUDIO="sound",SUBTITLES="subtitles"
480.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=19,RESOLUTION=1920x1080,CODECS="avc1.64001f,mp4a.40.2",AUDIO="sound"
1080.m3u8
''';

String _media(String name) => '''
#EXTM3U
#EXT-X-VERSION:7
#EXT-X-PLAYLIST-TYPE:VOD
#EXT-X-MAP:URI="$name.mp4",BYTERANGE="100@0"
#EXTINF:4.000000,
#EXT-X-BYTERANGE:10@100
$name.mp4
#EXTINF:4.000000,
#EXT-X-BYTERANGE:20
$name.mp4
#EXTINF:2.500000,
#EXT-X-BYTERANGE:30@130
$name.mp4
#EXT-X-ENDLIST
''';

void main() {
  final url = Uri.parse('https://tube.example/hls/master.m3u8');
  final pages = {
    '$url': _master,
    'https://tube.example/hls/1080.m3u8': _media('1080'),
    'https://tube.example/hls/480.m3u8': _media('480'),
    'https://tube.example/hls/0.m3u8': _media('0'),
  };
  Future<String> fetch(Uri uri) async => pages['$uri']!;

  test('picture and sound start from the segment of the moment', () async {
    final folder = Directory.systemTemp.createTempSync('fedi3_hls_test');
    addTearDown(() => folder.deleteSync(recursive: true));

    final video = await HlsSeek.load(url, fetch: fetch);
    expect(video.needed, isTrue);
    expect(video.duration, const Duration(milliseconds: 10500));
    expect(video.heights, [1080, 480]);
    expect(video.size(), (width: 1920, height: 1080));
    expect(video.size(height: 720), (width: 854, height: 480));

    final cut =
        await video.write(folder, const Duration(seconds: 5), height: 720);
    expect(cut.start, const Duration(seconds: 4));
    expect(File(cut.path).readAsStringSync(), '''
#EXTM3U
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="sound",NAME="Sound",URI="part1.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=9,RESOLUTION=854x480,CODECS="avc1.64001f,mp4a.40.2",AUDIO="sound"
part0.m3u8
''');
    expect(File('${folder.path}/part0.m3u8').readAsStringSync(), '''
#EXTM3U
#EXT-X-VERSION:7
#EXT-X-PLAYLIST-TYPE:VOD
#EXT-X-MAP:URI="https://tube.example/hls/480.mp4",BYTERANGE="100@0"
#EXTINF:4.000000,
#EXT-X-BYTERANGE:20@110
https://tube.example/hls/480.mp4
#EXTINF:2.500000,
#EXT-X-BYTERANGE:30@130
https://tube.example/hls/480.mp4
#EXT-X-ENDLIST
''');

    // Past the end there is still something to play.
    final last = await video.write(folder, const Duration(minutes: 1));
    expect(last.start, const Duration(seconds: 8));
    expect(File(last.path).readAsStringSync(), contains('1920x1080'));
  });

  test('other videos are left to the player', () async {
    for (final text in [
      _media('a').replaceAll(RegExp('#EXT-X-MAP.*\n'), ''),
      _media('a').replaceAll('#EXT-X-ENDLIST', ''),
      _media('a').replaceFirst('#EXTINF', '#EXT-X-KEY:METHOD=AES-128\n#EXTINF'),
    ]) {
      final video = await HlsSeek.load(
        url,
        fetch: (uri) async => uri == url ? _master : text,
      );
      expect(video.needed, isFalse);
      // The player takes the one with the highest bandwidth.
      expect(video.size(), (width: 1920, height: 1080));
    }
  });
}

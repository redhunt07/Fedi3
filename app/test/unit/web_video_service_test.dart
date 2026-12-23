/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/services/link_preview_repository.dart';
import 'package:fedi3/services/web_video_service.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

void main() {
  tearDown(CoreHttp.reset);

  WebVideo video(String url, {bool peertube = false}) =>
      WebVideo.of(Uri.parse(url), peertube: peertube)!;

  /// Every address asked, with [answer] as JSON and [file] for the streams.
  List<http.Request> serve(Object? answer, {int file = 206}) {
    final asked = <http.Request>[];
    CoreHttp.useTestClient(MockClient((request) async {
      asked.add(request);
      return request.headers.containsKey('Range')
          ? http.Response('', file)
          : http.Response(jsonEncode(answer), 200);
    }));
    return asked;
  }

  test('videos are recognised from the address of their page', () {
    const id = 'dQw4w9WgXcQ';
    for (final (url, host, expected) in [
      ('https://www.youtube.com/watch?v=$id&t=3', WebVideoHost.youtube, id),
      ('https://youtu.be/$id?si=x', WebVideoHost.youtube, id),
      ('https://m.youtube.com/shorts/$id', WebVideoHost.youtube, id),
      ('https://www.youtube.com/live/$id', WebVideoHost.youtube, id),
      ('https://vimeo.com/channels/x/123', WebVideoHost.vimeo, '123'),
      ('https://www.dailymotion.com/video/x9', WebVideoHost.dailymotion, 'x9'),
      ('https://dai.ly/x9', WebVideoHost.dailymotion, 'x9'),
    ]) {
      expect(video(url).host, host, reason: url);
      expect(video(url).id, expected, reason: url);
    }
    for (final url in [
      'https://www.youtube.com/@someone',
      'https://notyoutube.com/watch?v=$id',
      'https://vimeo.com/about',
      'https://example.org/w/9ucZrgZX4ncGemEhEuDhu6',
    ]) {
      expect(WebVideo.of(Uri.parse(url)), isNull, reason: url);
    }
    for (final path in ['w', 'videos/watch', 'videos/embed']) {
      final url = 'https://tube.example/$path/9ucZrgZX4ncGemEhEuDhu6';
      expect(video(url, peertube: true).id, '9ucZrgZX4ncGemEhEuDhu6');
    }
    expect(
        WebVideo.of(
            Uri.parse('https://tube.example/w/p/9ucZrgZX4ncGemEhEuDhu6'),
            peertube: true),
        isNull);
  });

  group('PeerTube', () {
    final page =
        video('https://tube.example/w/9ucZrgZX4ncGemEhEuDhu6', peertube: true);
    Map<String, Object?> file(int height, String url, {bool picture = true}) =>
        {
          'resolution': {'id': height},
          'hasVideo': picture,
          'hasAudio': true,
          'fileUrl': url,
        };
    const playlist = 'https://tube.example/a/master.m3u8';

    test('the sound alone is not the video', () async {
      final asked = serve({
        'files': [file(0, 'https://tube.example/0.mp4', picture: false)],
        'streamingPlaylists': [
          {'playlistUrl': playlist}
        ],
      });
      expect(await WebVideoService.instance.resolve(page), playlist);
      expect(asked.single.url.toString(),
          'https://tube.example/api/v1/videos/9ucZrgZX4ncGemEhEuDhu6');
    });

    test('takes the best size that is not too large', () async {
      serve({
        'files': [
          for (final h in [2160, 480, 1080, 720])
            file(h, 'https://tube.example/$h.mp4')
        ],
      });
      expect(await WebVideoService.instance.resolve(page),
          'https://tube.example/1080.mp4');
    });

    test('a whole file is preferred to its playlist, except live', () async {
      Map<String, Object?> answer(bool live) => {
            'isLive': live,
            'files': <Object>[],
            'streamingPlaylists': [
              {
                'playlistUrl': playlist,
                'files': [file(720, 'https://tube.example/720.mp4')],
              }
            ],
          };
      serve(answer(false));
      expect(await WebVideoService.instance.resolve(page),
          'https://tube.example/720.mp4');
      serve(answer(true));
      expect(await WebVideoService.instance.resolve(page), playlist);
    });

    test('a video without sound plays', () async {
      serve({
        'files': [
          {...file(400, 'https://tube.example/mute.mp4'), 'hasAudio': false}
        ],
      });
      expect(await WebVideoService.instance.resolve(page),
          'https://tube.example/mute.mp4');
    });

    test('files of the home network are refused', () async {
      serve({
        'files': [file(720, 'http://192.168.1.1/a.mp4')],
        'streamingPlaylists': [
          {'playlistUrl': 'http://127.0.0.1/a.m3u8'}
        ],
      });
      expect(await WebVideoService.instance.resolve(page), isNull);
    });
  });

  group('YouTube', () {
    final page = video('https://youtu.be/dQw4w9WgXcQ');
    const picture = 'https://media.example/v?a=1;2';
    const sound = 'https://media.example/a';
    Map<String, Object?> tracks() => {
          'playabilityStatus': {'status': 'OK'},
          'streamingData': {
            'adaptiveFormats': [
              {
                'mimeType': 'video/webm; codecs="vp9"',
                'height': 720,
                'url': 'https://media.example/w'
              },
              {
                'mimeType': 'video/mp4; codecs="avc1"',
                'height': 720,
                'url': picture
              },
              {
                'mimeType': 'audio/mp4; codecs="mp4a"',
                'bitrate': 9,
                'url': sound
              },
            ],
          },
        };

    test('picture and sound in two files play together', () async {
      serve(tracks());
      expect(
        await WebVideoService.instance.resolve(page),
        'edl://!no_clip;!no_chapters;%${picture.length}%$picture;!new_stream;'
        '!no_clip;!no_chapters;%${sound.length}%$sound',
      );
    });

    test('a file with both is preferred', () async {
      final answer = tracks();
      (answer['streamingData']! as Map)['formats'] = [
        {
          'mimeType': 'video/mp4; codecs="avc1, mp4a"',
          'height': 360,
          'url': 'https://media.example/18'
        }
      ];
      serve(answer);
      expect(await WebVideoService.instance.resolve(page),
          'https://media.example/18');
    });

    test('a refused file is for the browser', () async {
      serve(tracks(), file: 403);
      expect(await WebVideoService.instance.resolve(page), isNull);
    });

    test('a sign-in request is not worked around', () async {
      final asked = serve({
        'playabilityStatus': {'status': 'LOGIN_REQUIRED'}
      });
      expect(await WebVideoService.instance.resolve(page), isNull);
      expect(asked, hasLength(1));
    });
  });

  test('an encrypted Vimeo video is for the browser', () async {
    Map<String, Object?> config(Object? drm) => {
          'request': {
            'drm': drm,
            'files': {
              'hls': {
                'default_cdn': 'one',
                'cdns': {
                  'one': {'url': 'https://media.example/a.m3u8'}
                },
              },
            },
          },
        };
    final page = video('https://vimeo.com/123/abc123');
    serve(config({'asset': 'x'}));
    expect(await WebVideoService.instance.resolve(page), isNull);
    final asked = serve(config(null));
    expect(await WebVideoService.instance.resolve(page),
        'https://media.example/a.m3u8');
    expect(asked.single.url.query, 'h=abc123');
  });

  test('Dailymotion gives its playlist', () async {
    serve({
      'qualities': {
        'auto': [
          {
            'type': 'application/x-mpegURL',
            'url': 'https://media.example/d.m3u8'
          }
        ]
      }
    });
    expect(
        await WebVideoService.instance
            .resolve(video('https://www.dailymotion.com/video/x9')),
        'https://media.example/d.m3u8');
  });

  test('a page that says it is PeerTube has a video to play', () async {
    CoreHttp.useTestClient(MockClient((_) async => http.Response(
          '<meta property="og:platform" content="PeerTube">'
          '<meta property="og:title" content="Clip">',
          200,
          headers: {'content-type': 'text/html'},
        )));
    final preview = await LinkPreviewRepository.instance
        .get('https://tube.example/w/9ucZrgZX4ncGemEhEuDhu6');
    expect(preview?.webVideo?.host, WebVideoHost.peertube);
    expect(preview?.title, 'Clip');
  });
}

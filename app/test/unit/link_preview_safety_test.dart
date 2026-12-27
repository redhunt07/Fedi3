/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/services/link_preview_repository.dart';
import 'package:fedi3/services/public_web_address.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

void main() {
  tearDown(CoreHttp.reset);

  test('only addresses of the internet are public', () {
    for (final url in [
      'https://example.org/a',
      'http://sub.example.org:8080/',
      'https://8.8.8.8/',
      'https://[2606:4700::1111]/',
      'https://xn--caff-8oa.example/',
    ]) {
      expect(isPublicWebAddress(Uri.parse(url)), isTrue, reason: url);
    }
    for (final url in [
      'ftp://example.org/',
      'file:///etc/hosts',
      'http://localhost:8788/',
      'http://app.localhost/',
      'http://router/',
      'http://nas.local/',
      'http://nas.home.arpa./',
      'http://127.0.0.1/',
      'http://127.1/',
      'http://2130706433/',
      'http://10.0.0.5/',
      'http://100.64.0.1/',
      'http://169.254.1.1/',
      'http://172.20.0.1/',
      'http://192.168.1.1/',
      'http://[::1]/',
      'http://[::ffff:192.168.1.1]/',
      'http://[fd00::1]/',
      'http://[fe80::1]/',
    ]) {
      expect(isPublicWebAddress(Uri.parse(url)), isFalse, reason: url);
    }
  });

  test('a preview does not follow a redirect into the home network', () async {
    final asked = <String>[];
    CoreHttp.useTestClient(MockClient((request) async {
      asked.add(request.url.toString());
      return http.Response('', 302,
          headers: {'location': 'http://192.168.1.1/status'});
    }));
    final preview =
        await LinkPreviewRepository.instance.get('https://example.org/moved');
    expect(preview, isNull);
    expect(asked, ['https://example.org/moved']);
  });

  test('a preview follows public redirects and resolves its picture', () async {
    CoreHttp.useTestClient(MockClient((request) async {
      if (request.url.path == '/old') {
        return http.Response('', 301, headers: {'location': '/new/page'});
      }
      return http.Response(
        '<meta property="og:title" content="Title">'
        '<meta property="og:image" content="/pic.jpg">'
        '<meta property="og:video" content="http://127.0.0.1/v.mp4">',
        200,
        headers: {'content-type': 'text/html'},
      );
    }));
    final preview =
        await LinkPreviewRepository.instance.get('https://example.org/old');
    expect(preview?.title, 'Title');
    expect(preview?.imageUrl, 'https://example.org/pic.jpg');
    expect(preview?.videoUrl, isNull);
  });

  test('a preview reads only the start of a very long page', () async {
    var sent = 0;
    CoreHttp.useTestClient(MockClient.streaming((request, _) async {
      Stream<List<int>> body() async* {
        yield '<title>Long</title>'.codeUnits;
        for (var i = 0; i < 1000; i++) {
          sent++;
          yield List.filled(64 * 1024, 32);
        }
      }

      return http.StreamedResponse(body(), 200,
          headers: {'content-type': 'text/html'});
    }));
    final preview =
        await LinkPreviewRepository.instance.get('https://example.org/long');
    expect(preview?.title, 'Long');
    expect(sent, lessThan(10));
  });

  test('apostrophes and escaped characters stay in the text', () async {
    CoreHttp.useTestClient(MockClient((_) async => http.Response(
          '<head><meta property="og:title" content="L\'inflazione &amp; noi">'
          '<meta name="description" content="E&amp;#x27; pi&amp;ugrave; '
          '&amp;#034;alta&amp;#034; &lt;ora&gt;">'
          "<meta content='https://example.org/a.jpg?w=1&amp;h=2' "
          "property='og:image'></head>",
          200,
          headers: {'content-type': 'text/html; charset=utf-8'},
        )));
    final preview =
        await LinkPreviewRepository.instance.get('https://example.org/quote');
    expect(preview?.title, "L'inflazione & noi");
    expect(preview?.description, 'E\' più "alta" <ora>');
    expect(preview?.imageUrl, 'https://example.org/a.jpg?w=1&h=2');
  });

  test('the logo of a site is not a video', () async {
    http.Response page(String address) => http.Response(
          '<title>News</title><script type="application/ld+json">'
          '{"logo":{"contentUrl":"https://example.org/logo.png"},'
          '"x":{"contentUrl":"$address"}}</script>',
          200,
          headers: {'content-type': 'text/html'},
        );
    CoreHttp.useTestClient(MockClient((request) async => page(
        request.url.path == '/article'
            ? 'https://example.org/cover.jpg'
            : 'https://example.org/clip.mp4')));
    final article =
        await LinkPreviewRepository.instance.get('https://example.org/article');
    expect(article?.videoUrl, isNull);
    final clip =
        await LinkPreviewRepository.instance.get('https://example.org/clip');
    expect(clip?.videoUrl, 'https://example.org/clip.mp4');
  });
}

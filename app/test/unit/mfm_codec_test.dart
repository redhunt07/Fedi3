/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/utils/mfm_codec.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  group('MfmCodec (AF-01..05)', () {
    test('AF-01 escapes <, &, double and single quotes', () {
      final html = MfmCodec.toHtml('1 < 2 & 3 "quoted" \'single\'');
      expect(html, contains('&lt;'));
      expect(html, contains('&amp;'));
      expect(html, contains('&quot;'));
      expect(html, contains('&#39;'));
      expect(html, isNot(contains('<b>')));
    });

    test('AF-02 text without MFM markers is still escaped HTML', () {
      final html = MfmCodec.toHtml('plain <script>alert(1)</script> & text');
      expect(html, startsWith('<p>'));
      expect(html, endsWith('</p>'));
      expect(html, contains('&lt;script&gt;'));
      expect(html, contains('&amp;'));
      expect(html, isNot(contains('<script>')));
    });

    test('AF-03 newlines become <br>', () {
      final html = MfmCodec.toHtml('line one\nline two');
      expect(html, contains('<br>'));
      expect(html, contains('line one'));
      expect(html, contains('line two'));
    });

    test('AF-04 MFM markers produce expected HTML', () {
      final html = MfmCodec.toHtml('**bold** ~~gone~~ `code` :blob:');
      expect(html, contains('<strong>bold</strong>'));
      expect(html, contains('<del>gone</del>'));
      expect(html, contains('<code>code</code>'));
    });

    test('AF-06 headings, lists, quotes and code blocks produce HTML blocks',
        () {
      final html = MfmCodec.toHtml(
          '# Titolo\n\n> citazione\n\n- uno\n- due\n\n1. primo\n\n```\ncode\n```');
      expect(html, contains('<h1>Titolo</h1>'));
      expect(html, contains('<blockquote>'));
      expect(html, contains('<ul><li>uno</li><li>due</li></ul>'));
      expect(html, contains('<ol><li>primo</li></ol>'));
      expect(html, contains('<pre><code>code</code></pre>'));
    });

    test('AF-07 markdown links and MFM style tokens are converted', () {
      final html = MfmCodec.toHtml(
          '[Fedi3](https://fedi3.test) \$[x2 grande] \$[font.serif testo]');
      expect(html, contains('<a href="https://fedi3.test">Fedi3</a>'));
      expect(html, contains('font-size:2em'));
      expect(html, contains('font-family:serif'));
    });

    test('AF-08 hasMarkers detects block markers', () {
      expect(MfmCodec.hasMarkers('# Titolo'), isTrue);
      expect(MfmCodec.hasMarkers('- voce'), isTrue);
      expect(MfmCodec.hasMarkers('```code```'), isTrue);
      expect(MfmCodec.hasMarkers('solo testo'), isFalse);
    });

    test('a published text comes back as it was written', () {
      for (final text in [
        'one\ntwo\n\nthree & <four>',
        '# Title\n\n> quote\n> second line\n\n- one\n- **two**\n\n1. first\n2. second',
        '```\nlet a = 1;\n\n  b\n```\n\n---\n\nend',
        '**bold** *thin* ~~gone~~ `code` [site](https://a.test/?a=1&b=2)',
        '\$[x1.5 large] \$[font.serif text] \$[center middle]',
        'hello #tag @bob@a.test :blob: 5 * 3',
      ]) {
        expect(MfmCodec.fromHtml(MfmCodec.toHtml(text)), text);
      }
    });

    test('a text of another program keeps its lines and links', () {
      expect(
          MfmCodec.fromHtml('<p>one<br/>two</p>\n<div><p>three</p></div>'
              '<p>hi <a href="https://a.test/@bob"><span>@bob</span></a></p>'),
          'one\ntwo\n\nthree\n\nhi [@bob](https://a.test/@bob)');
      expect(MfmCodec.fromHtml('no tags &amp; more'), 'no tags & more');
      expect(MfmCodec.fromHtml(''), '');
    });

    test('links made when the post was published do not reach the editor', () {
      expect(
          MfmCodec.fromHtml(
              '<p><a href="https://a.test/users/bob" class="u-url mention">@bob@a.test</a> '
              '<a href="https://me.test/tags/x" class="mention hashtag" rel="tag">#x</a> '
              '<a href="https://b.test/?a=1&amp;b=2" rel="nofollow noopener">https://b.test/?a=1&amp;b=2</a></p>'),
          '@bob@a.test #x https://b.test/?a=1&b=2');
    });

    test('AF-05 empty input yields an empty string, not an empty paragraph',
        () {
      expect(MfmCodec.toHtml(''), '');
      expect(MfmCodec.toHtml('   \n  '), '');
    });
  });
}

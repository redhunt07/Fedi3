/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/utils/news_html.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  group('cleanArticle', () {
    test('keeps text, links and pictures and drops what can run or track', () {
      final clean = cleanArticle(
        '<p onclick="steal()" style="color:red" class="x">Hello <a href="/more" '
        'target="_blank" onmouseover="x()">more</a></p>'
        '<script>alert(1)</script><iframe src="https://ads.example/x"></iframe>'
        '<form action="/login"><input name="password"></form>'
        '<img src="/a.jpg" width="640" height="360" onerror="x()">'
        '<img src="https://track.example/p.gif" width="1" height="1">'
        '<a href="javascript:alert(1)">bad</a>',
        baseUrl: 'https://blog.example/posts/1',
      ).html;
      expect(clean, contains('<p>Hello <a href="https://blog.example/more">'));
      expect(clean, contains('src="https://blog.example/a.jpg"'));
      expect(clean, contains('width="640"'));
      for (final gone in [
        'script',
        'iframe',
        'form',
        'input',
        'onclick',
        'onerror',
        'onmouseover',
        'style',
        'class',
        'target',
        'track.example',
        'javascript',
      ]) {
        expect(clean, isNot(contains(gone)), reason: gone);
      }
      // The text of a link that leads nowhere safe stays, as text.
      expect(clean, contains('bad'));
    });

    test('takes the real address of pictures that load late', () {
      final clean = cleanArticle(
        '<img src="data:image/gif;base64,AAAA" data-src="https://cdn.example/real.jpg">',
      ).html;
      expect(clean, contains('src="https://cdn.example/real.jpg"'));
      expect(clean, isNot(contains('data:')));
    });

    test('shows no pictures when they are off', () {
      final clean = cleanArticle(
        '<figure><img src="https://cdn.example/a.jpg"><figcaption>A hill</figcaption></figure><p>Text</p>',
        images: false,
      ).html;
      expect(clean, '<p>Text</p>');
    });

    test('does not repeat the title and the reading time', () {
      final clean = cleanArticle(
        '<div><div><p>4 min read</p></div></div>'
        '<h2><a href="https://site.example/a">The  Big\n News</a></h2>'
        '<p>It happened today.</p><h2>What comes next</h2>',
        title: 'The big news',
      ).html;
      expect(clean, isNot(contains('min read')));
      expect(clean, isNot(contains('Big')));
      expect(clean, contains('It happened today.'));
      expect(clean, contains('What comes next'));
    });

    test('leaves the picture of the article where the text opens with it', () {
      final clean = cleanArticle(
        '<figure><img src="https://cdn.example/lead-1024x576.jpg">'
        '<figcaption>The lake at dawn</figcaption></figure><p>Text</p>'
        '<img src="https://cdn.example/lead.jpg?w=300">',
        leadImage: 'https://cdn.example/lead.jpg',
      );
      expect(clean.opensWithLead, isTrue);
      expect('<img'.allMatches(clean.html), hasLength(1));
      expect(clean.html, contains('The lake at dawn'));
    });

    test('drops the picture of the article when it comes after some text', () {
      final clean = cleanArticle(
        '<p>Text first</p><figure><img src="https://cdn.example/lead.jpg">'
        '<figcaption>Shown above</figcaption></figure><p>More</p>',
        leadImage: 'https://cdn.example/lead.jpg',
      );
      expect(clean.opensWithLead, isFalse);
      expect(clean.html, '<p>Text first</p><p>More</p>');
    });

    test('what a picture says when pointed at becomes its caption', () {
      final clean = cleanArticle(
        '<img src="https://comic.example/1.png" title="The joke is in here, as always." alt="x">',
      ).html;
      expect(clean, startsWith('<figure><img'));
      expect(clean,
          contains('<figcaption>The joke is in here, as always.</figcaption>'));
    });
  });

  group('isFullArticle', () {
    test('tells an article from its first lines', () {
      final long = '<p>${List.filled(200, 'word').join(' ')}</p>';
      expect(isFullArticle(long, 'word word'), isTrue);
      expect(isFullArticle('<p>Only a line</p>', 'Only a line'), isFalse);
      expect(isFullArticle(null, 'Saved elsewhere'), isFalse);
      // A comic strip is its picture.
      expect(isFullArticle('<img src="https://c.example/1.png">', ''), isTrue);
    });
  });
}

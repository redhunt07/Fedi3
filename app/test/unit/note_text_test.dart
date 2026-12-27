import 'package:fedi3/ui/utils/note_text.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('editing a post keeps its lines', () {
    expect(noteHtmlToPlainText('<p>one<br>two<br/>three</p>\n<p>four</p>'),
        'one\ntwo\nthree\n\nfour');
    expect(noteHtmlToPlainText('hi <a href="https://a.test/@bob">@bob</a>'),
        'hi @bob');
    // Written by the author as &lt;: it is text, not a tag.
    expect(noteHtmlToPlainText('<p>a &amp;lt; b &amp; c</p>'), 'a &lt; b & c');
    expect(noteHtmlToPlainText(''), '');
  });

  test('the preview is of the first linked page', () {
    expect(firstLinkedPage('<p>read https://news.test/a?b=1&amp;c=2. Now</p>'),
        'https://news.test/a?b=1&c=2');
    expect(
        firstLinkedPage('<a href="https://a.test/@bob">@bob</a> '
            '<a class="mention hashtag" href="https://a.test/tags/x">#x</a> '
            '<a href="https://news.test/s">news.test/s</a>'),
        'https://news.test/s');
    expect(
        firstLinkedPage('https://a.test/photo.jpg',
            exclude: {'https://a.test/photo.jpg'}),
        isNull);
    expect(firstLinkedPage('<p>no links</p>'), isNull);
  });

  test('a hashtag link is recognised from its href', () {
    expect(hashtagFromUrl('#palermo'), 'palermo');
    expect(hashtagFromUrl('https://a.test/tags/sicilia'), 'sicilia');
    expect(hashtagFromUrl('https://a.test/tags/citt%C3%A0'), 'città');
    expect(hashtagFromUrl('https://a.test/users/bob'), isNull);
    expect(hashtagFromUrl('https://a.test/page'), isNull);
    expect(hashtagFromUrl('#'), isNull);
  });
}

import 'package:flutter_test/flutter_test.dart';
import 'package:fedi3/model/note_models.dart';
import 'package:fedi3/ui/utils/blurhash_color.dart';

void main() {
  test('blurhash average colour comes from the DC component', () {
    // Reference hash from the blurhash README: average colour #6F6045-ish.
    final color = blurhashAverageColor('LEHV6nWB2yk8pyo0adR*.7kCMdnj');
    expect(color, isNotNull);
    expect(color!.a, 1.0);
    expect(blurhashAverageColor(''), isNull);
    expect(blurhashAverageColor('L!!'), isNull);
    expect(blurhashAverageColor(null), isNull);
  });

  test('attachments keep size, blurhash and alt text', () {
    final list = NoteAttachment.parseList([
      {
        'type': 'Document',
        'url': 'https://example.test/a.jpg',
        'mediaType': 'image/jpeg',
        'width': 1080,
        'height': '1350',
        'blurhash': 'LEHV6nWB2yk8pyo0adR*.7kCMdnj',
        'name': 'A cat',
      },
      {'url': 'https://example.test/b.jpg'},
    ]);
    expect(list.first.aspectRatio, closeTo(0.8, 0.001));
    expect(list.first.description, 'A cat');
    expect(list.first.blurhash, isNotNull);
    expect(list.last.aspectRatio, isNull);
  });
}

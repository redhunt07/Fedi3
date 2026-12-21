import 'package:fedi3/model/note_models.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  Note parse(String kind, String? expiry) => Note.tryParse({
        'type': 'Note',
        'id': 'https://example.test/objects/1',
        'fedi3MediaKind': kind,
        if (expiry != null) 'expiresAt': expiry,
      })!;

  test('story expires at its absolute timestamp, including missing expiry', () {
    expect(parse('story', '2000-01-01T00:00:00Z').isExpired, isTrue);
    expect(parse('story', '2999-01-01T00:00:00Z').isExpired, isFalse);
    expect(parse('story', null).isExpired, isTrue);
    expect(parse('story', 'invalid').isExpired, isTrue);
    expect(parse('reel', null).isExpired, isFalse);
    expect(parse('', null).isExpired, isFalse);
  });

  test('a live announcement is recognised so the feed can leave it out', () {
    expect(parse('live', '2999-01-01T00:00:00Z').isLive, isTrue);
    expect(parse('live', null).isStory, isFalse);
    expect(parse('story', null).isLive, isFalse);
    expect(parse('', null).isLive, isFalse);
  });
}

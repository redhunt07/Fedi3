/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/utils/chat_text.dart';
import 'package:flutter_test/flutter_test.dart';

List<String> _parts(String text) => [
      for (final p in parseChatText(text))
        switch (p) {
          PlainPart() => p.text,
          LinkPart() => '<${p.url}>',
          MentionPart() => '{${p.username}|${p.host}}',
        },
    ];

void main() {
  test('addresses leave the punctuation to the sentence', () {
    expect(_parts('see https://a.org/x?y=1. ok'),
        ['see ', '<https://a.org/x?y=1>', '. ok']);
    expect(_parts('(https://a.org/b)'), ['(', '<https://a.org/b>', ')']);
    expect(_parts('www.a.org/x!'), ['<https://www.a.org/x>', '!']);
    expect(_parts('HTTPS://A.org'), ['<HTTPS://A.org>']);
  });

  test('mentions are not e-mail addresses nor parts of a link', () {
    expect(_parts('hi @bob@Social.example, you'),
        ['hi ', '{bob|social.example}', ', you']);
    expect(_parts('@bob.'), ['{bob|}', '.']);
    expect(_parts('write to bob@a.org'), ['write to bob@a.org']);
    expect(_parts('https://a.org/@bob'), ['<https://a.org/@bob>']);
    expect(_parts('@a@b.org @c@d.org'), ['{a|b.org}', ' ', '{c|d.org}']);
    expect(_parts('@ home'), ['@ home']);
  });

  test('the pieces give the text back', () {
    for (final text in [
      '',
      'a\nb @x@y.zz, www.z.it). @@ http:// https://x',
      '🦊 @però@città.it :cat:',
    ]) {
      expect(parseChatText(text).map((p) => p.text).join(), text);
    }
  });

  test('a line of preview has short names', () {
    expect(shortMentions('ciao @bob@a.org e me@b.org'), 'ciao @bob e me@b.org');
  });
}

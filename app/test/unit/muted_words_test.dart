/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/model/note_models.dart';
import 'package:fedi3/utils/muted_words.dart';
import 'package:flutter_test/flutter_test.dart';

// The same cases as the core's `muted_words.rs`: the two must agree, or a post
// hidden on the screen would come back at the next refresh.
MutedWords muted(List<String> entries) =>
    MutedWords(entries.map((e) => MutedWords.normalize(e)!));

Map<String, dynamic> note(String content) =>
    {'type': 'Note', 'content': content};

void main() {
  test('what is typed becomes one spelling', () {
    expect(MutedWords.normalize('  Elezioni   2027 '), 'elezioni 2027');
    expect(MutedWords.normalize('#Gatti'), '#gatti');
    expect(MutedWords.normalize('##Gatti'), '#gatti');
    expect(MutedWords.normalize('C++'), 'c++');
    for (final nothing in ['', '   ', '#', '!!!', '#due parole', '#no-dash']) {
      expect(MutedWords.normalize(nothing), isNull, reason: nothing);
    }
    expect(MutedWords.normalize('a' * 81), isNull);
  });

  test('a word matches whole words in any case', () {
    final words = muted(['gatti']);
    expect(words.hides(note('<p>Adoro i GATTI!</p>')), isTrue);
    expect(words.hides(note('guarda #gatti')), isTrue);
    expect(words.hides(note('<p>i gattini e i miagolagatti</p>')), isFalse);
    expect(words.hides(note('gatti_neri')), isFalse);
    expect(MutedWords.none.hides(note('gatti')), isFalse);
  });

  test('a phrase and a word with symbols match', () {
    final words = muted(['grande fratello', 'c++', 'è']);
    expect(words.hides(note('Stasera il Grande Fratello.')), isTrue);
    expect(words.hides(note('un grande, fratello')), isFalse);
    expect(words.hides(note('scrivo in C++ da anni')), isTrue);
    expect(words.hides(note("com'è andata")), isTrue);
    expect(words.hides(note('perché')), isFalse);
  });

  test('tags do not join nor split words', () {
    expect(
        muted(['ciaomondo']).hides(note('<p>ciao</p><p>mondo</p>')), isFalse);
    expect(muted(['mondo']).hides(note('ciao<br>mondo')), isTrue);
    const mastodon =
        '<p>foto <a href="https://m.example/tags/gatti" class="mention hashtag" rel="tag">#<span>Gatti</span></a></p>';
    expect(muted(['#gatti']).hides(note(mastodon)), isTrue);
    expect(muted(['spoiler']).hides(note('no &lt;spoiler&gt; qui')), isTrue);
    expect(muted(["l'ora"]).hides(note('L&#39;ora')), isTrue);
    expect(muted(["l'ora"]).hides(note('l&#x27;ora')), isTrue);
  });

  test('a hashtag matches only the hashtag', () {
    final words = muted(['#gatti']);
    expect(words.hides(note('parlo di gatti')), isFalse);
    expect(words.hides(note('parlo di #Gatti.')), isTrue);
    expect(words.hides(note('#gattini')), isFalse);
    final listed = {
      'content': '<p>foto</p>',
      'tag': [
        {'type': 'Mention', 'name': '#cani'},
        {'type': 'Hashtag', 'name': '#Gatti'},
      ],
    };
    expect(words.hides(listed), isTrue);
    expect(muted(['gatti']).hides(listed), isTrue);
    expect(muted(['#cani']).hides(listed), isFalse);
  });

  test('warnings, descriptions and poll options count', () {
    final words = muted(['calcio']);
    expect(words.hides({'summary': 'Calcio', 'content': '…'}), isTrue);
    expect(
        words.hides({
          'content': '',
          'attachment': [
            {'name': 'Una partita di calcio'}
          ],
        }),
        isTrue);
    expect(
        words.hides({
          'content': 'sport?',
          'oneOf': [
            {'name': 'Tennis'},
            {'name': 'Calcio'}
          ],
        }),
        isTrue);
  });

  test('a boost says how many others boosted the post', () {
    Map<String, dynamic> boost([List<String>? others]) => {
          'type': 'Announce',
          'id': 'https://a.test/boost/1',
          'actor': 'https://a.test/users/anna',
          'object': {
            'id': 'https://b.test/notes/1',
            'type': 'Note',
            'attributedTo': 'https://b.test/users/bob',
            'content': 'ciao',
          },
          if (others != null) 'fedi3BoostedBy': others,
        };
    expect(TimelineItem.tryFromActivity(boost())!.alsoBoostedBy, 0);
    final many = TimelineItem.tryFromActivity(
        boost(['https://c.test/users/carla', 'https://d.test/users/dario']))!;
    expect(many.alsoBoostedBy, 2);
    expect(many.boostedBy, 'https://a.test/users/anna');
  });
}

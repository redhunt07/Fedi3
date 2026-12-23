/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/model/note_models.dart';
import 'package:fedi3/state/note_edits.dart';
import 'package:flutter_test/flutter_test.dart';

Note _note(String id, String html) =>
    Note.tryParse({'id': id, 'type': 'Note', 'content': html})!;

void main() {
  test('every copy of an edited post shows its last text', () {
    const id = 'https://a.example/notes/1';
    var heard = 0;
    void listen() => heard++;
    NoteEdits.changes.addListener(listen);
    addTearDown(() => NoteEdits.changes.removeListener(listen));

    NoteEdits.add(_note(id, 'one'), _note(id, 'two'));
    NoteEdits.add(_note(id, 'two'), _note(id, 'three'));
    expect(heard, 2);
    expect(NoteEdits.latest(_note(id, 'one')).contentHtml, '<p>three</p>');
    expect(NoteEdits.latest(_note(id, 'two')).contentHtml, '<p>three</p>');

    // An edit made on another device, and a different post, stay as they are.
    expect(NoteEdits.latest(_note(id, 'four')).contentHtml, '<p>four</p>');
    expect(
      NoteEdits.latest(_note('https://a.example/notes/2', 'one')).contentHtml,
      '<p>one</p>',
    );

    // Going back to the first text is an edit too.
    NoteEdits.add(_note(id, 'three'), _note(id, 'one'));
    expect(NoteEdits.latest(_note(id, 'one')).contentHtml, '<p>one</p>');
    expect(NoteEdits.latest(_note(id, 'two')).contentHtml, '<p>one</p>');
  });

  test('a deleted post is deleted on every page', () {
    var heard = 0;
    void listen() => heard++;
    NoteEdits.changes.addListener(listen);
    addTearDown(() => NoteEdits.changes.removeListener(listen));

    const id = 'https://a.example/notes/3';
    expect(NoteEdits.isDeleted(id), isFalse);
    NoteEdits.delete(id);
    expect(NoteEdits.isDeleted(id), isTrue);
    expect(heard, 1);
  });
}

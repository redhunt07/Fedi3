/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart';

import '../model/note_models.dart';

/// Posts edited or deleted here since the app started.
///
/// The same post is on several pages, each with the copy it downloaded: they all
/// show the new text at once. A copy with a text that was never here, such as an
/// edit from another device, is newer and stays as it is.
class NoteEdits {
  NoteEdits._();

  static final Map<String, ({Set<String> old, Note latest})> _edits = {};
  static final ValueNotifier<int> _changes = ValueNotifier(0);
  static Listenable get changes => _changes;

  static void add(Note before, Note after) {
    final old = {...?_edits[after.id]?.old, before.contentHtml}
      ..remove(after.contentHtml);
    _edits[after.id] = (old: old, latest: after);
    _changes.value++;
  }

  static final Set<String> _deleted = {};

  static void delete(String id) {
    _deleted.add(id);
    _changes.value++;
  }

  static bool isDeleted(String id) => _deleted.contains(id);

  static Note latest(Note note) {
    final edit = _edits[note.id];
    // The text is the same when only the media or the warning changed.
    return edit != null &&
            (edit.old.contains(note.contentHtml) ||
                edit.latest.contentHtml == note.contentHtml)
        ? edit.latest
        : note;
  }
}

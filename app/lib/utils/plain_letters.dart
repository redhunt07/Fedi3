/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

const _accented = 'àáâäãåèéêëìíîïòóôöõùúûüçñ';
const _plain = 'aaaaaaeeeeiiiiooooouuuucn';

/// [text] in lower case and without accents, to compare what people type.
String plainLetters(String text) {
  final out = StringBuffer();
  for (final letter in text.toLowerCase().split('')) {
    final i = _accented.indexOf(letter);
    out.write(i < 0 ? letter : _plain[i]);
  }
  return out.toString();
}

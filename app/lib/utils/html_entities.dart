/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:html/parser.dart' show parseFragment;

final _entity = RegExp(r'&(?:#\d+|#[xX][0-9a-fA-F]+|[a-zA-Z][a-zA-Z0-9]*);');

/// [text] with its HTML entities as characters. Some sites escape them twice.
String decodeHtmlEntities(String text) {
  var out = text;
  for (var i = 0; i < 2 && _entity.hasMatch(out); i++) {
    out = out.replaceAllMapped(
        _entity, (m) => parseFragment(m[0]!).text ?? m[0]!);
  }
  return out;
}

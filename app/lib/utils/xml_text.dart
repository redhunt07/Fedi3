/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:typed_data';

/// The text of an XML file, which says by itself how it is encoded: by the mark
/// at its start, or by name in its first line. UTF-8 when it does not.
String decodeXmlText(Uint8List bytes) {
  final utf16 = switch (bytes) {
    [0xFF, 0xFE, ...] => Endian.little,
    [0xFE, 0xFF, ...] => Endian.big,
    _ => null,
  };
  if (utf16 != null) {
    final data = ByteData.sublistView(bytes);
    return String.fromCharCodes([
      for (var i = 2; i + 1 < bytes.length; i += 2) data.getUint16(i, utf16),
    ]);
  }
  try {
    return utf8.decode(bytes);
  } on FormatException {
    final start = latin1.decode(bytes.take(200).toList()).toLowerCase();
    final western =
        RegExp('encoding\\s*=\\s*["\'](iso-8859-1|iso-8859-15|windows-1252)')
            .hasMatch(start);
    return western
        ? latin1.decode(bytes)
        : utf8.decode(bytes, allowMalformed: true);
  }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:path_provider/path_provider.dart';

/// A recorded voice or video message, ready to be sent.
class RecordedNote {
  const RecordedNote({
    required this.name,
    required this.bytes,
    required this.duration,
    this.waveform,
  });

  final String name;
  final Uint8List bytes;
  final Duration duration;
  final String? waveform;

  /// Fields of the attachment besides the ones of the file.
  Map<String, dynamic> get details => {
        'note': true,
        'durationMs': duration.inMilliseconds,
        if (waveform != null) 'waveform': waveform,
      };
}

/// The file of a recording in progress.
///
/// The recorders write what the user says in the clear: the file has to go
/// away in every case, sent or not.
class NoteFile {
  NoteFile(this.path);

  final String path;

  static Future<NoteFile> create(String extension) async {
    final directory = await getTemporaryDirectory();
    final id = DateTime.now().microsecondsSinceEpoch;
    return NoteFile('${directory.path}${Platform.pathSeparator}'
        'fedi3_note_$id.$extension');
  }

  /// Reads the recording and deletes its file. Null when nothing was recorded.
  Future<Uint8List?> take() async {
    try {
      final bytes = await File(path).readAsBytes();
      return bytes.isEmpty ? null : bytes;
    } on FileSystemException {
      return null;
    } finally {
      await delete();
    }
  }

  Future<void> delete() async {
    try {
      await File(path).delete();
    } on FileSystemException catch (error) {
      debugPrint('Recording not deleted: ${error.osError?.message}');
    }
  }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:file_selector_platform_interface/file_selector_platform_interface.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

/// Chooses files on Android with `FilePicker.kt`.
///
/// The plugin reads the file on the main thread and lets most failures of the
/// app that owns it, such as a cloud drive, close Fedi3.
class AndroidFilePicker extends FileSelectorPlatform {
  AndroidFilePicker() {
    channel.setMethodCallHandler((call) async {
      if (call.method == 'reading') reading.value = true;
    });
  }

  static const channel = MethodChannel('org.fedi3.client/files');

  /// Whether chosen files are being copied: a cloud drive has to download them.
  static final ValueNotifier<bool> reading = ValueNotifier(false);

  static int _open = 0;

  @override
  Future<XFile?> openFile({
    List<XTypeGroup>? acceptedTypeGroups,
    String? initialDirectory,
    String? confirmButtonText,
  }) async {
    final file = (await _pick(acceptedTypeGroups, multiple: false)).firstOrNull;
    if (file is _FailedFile) throw file.error;
    return file;
  }

  /// A file that could not be read is in the list too, and throws a
  /// [PickedFileException] when it is read: the others are still usable.
  @override
  Future<List<XFile>> openFiles({
    List<XTypeGroup>? acceptedTypeGroups,
    String? initialDirectory,
    String? confirmButtonText,
  }) =>
      _pick(acceptedTypeGroups, multiple: true);

  Future<List<XFile>> _pick(List<XTypeGroup>? groups,
      {required bool multiple}) async {
    final accepted = groups ?? const <XTypeGroup>[];
    // A group that allows everything wins over the others.
    final all = accepted.any((group) => group.allowsAny);
    _open++;
    try {
      final files = await channel.invokeListMethod<Map<Object?, Object?>>(
        'open',
        {
          'multiple': multiple,
          'mimeTypes': [
            if (!all)
              for (final group in accepted) ...?group.mimeTypes,
          ],
          'extensions': [
            if (!all)
              for (final group in accepted) ...?group.extensions,
          ],
        },
      );
      return [for (final file in files ?? const []) _file(file)];
    } finally {
      if (--_open == 0) reading.value = false;
    }
  }

  static XFile _file(Map<Object?, Object?> file) {
    final name = file['name'] as String? ?? '';
    final path = file['path'] as String?;
    if (path != null) {
      return XFile(path, name: name, mimeType: file['mimeType'] as String?);
    }
    debugPrint('file not read: ${file['detail']}');
    return _FailedFile(
      name,
      PickedFileException(name, tooLarge: file['error'] == 'tooLarge'),
    );
  }
}

/// A chosen file could not be read, or is too large to be handled.
class PickedFileException implements Exception {
  const PickedFileException(this.name, {this.tooLarge = false});

  final String name;
  final bool tooLarge;

  @override
  String toString() =>
      tooLarge ? 'File too large: $name' : 'File not readable: $name';
}

class _FailedFile extends XFile {
  _FailedFile(this._name, this.error) : super('');

  final String _name;
  final PickedFileException error;

  @override
  String get name => _name;

  @override
  Future<int> length() => Future.error(error);

  @override
  Future<Uint8List> readAsBytes() => Future.error(error);

  @override
  Future<String> readAsString({Encoding encoding = utf8}) =>
      Future.error(error);

  @override
  Stream<Uint8List> openRead([int? start, int? end]) => Stream.error(error);
}

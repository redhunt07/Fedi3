/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:path_provider/path_provider.dart';

/// The calls this device is done with: answered, refused or already told of as
/// missed.
///
/// They are on the disk because the app and its Android service watch for calls
/// in turn and read the same recent signals again.
class SettledCalls {
  SettledCalls._();

  static const _kept = 50;
  static Directory? _directory;

  static Future<File> _file() async {
    final directory = _directory ??= await getApplicationSupportDirectory();
    return File('${directory.path}${Platform.pathSeparator}settled_calls');
  }

  // Synchronous: a few hundred bytes, and two calls cannot overlap.
  static List<String> _read(File file) =>
      file.existsSync() ? file.readAsLinesSync() : const [];

  static Future<bool> contains(String callId) async {
    try {
      return _read(await _file()).contains(callId);
    } catch (_) {
      return false;
    }
  }

  /// False when [callId] was settled before.
  static Future<bool> settle(String callId) async {
    try {
      final file = await _file();
      final calls = _read(file);
      if (calls.contains(callId)) return false;
      file.writeAsStringSync(
          [callId, ...calls.take(_kept - 1)].map((id) => '$id\n').join());
    } catch (error) {
      // Better to tell of a call twice than not at all.
      debugPrint('[call] settled call not kept: $error');
    }
    return true;
  }

  @visibleForTesting
  static void useDirectory(Directory? directory) => _directory = directory;
}

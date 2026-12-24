/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:path_provider/path_provider.dart';

/// Remembers which limits of Android the user was told about.
///
/// Some phones set them again when the app is updated, and calls would then
/// stop ringing on the locked screen without a word.
class LimitsNotice {
  LimitsNotice._();

  static Directory? _directory;

  /// Whether one of [limits] is there that was not at the last look.
  static Future<bool> due(Set<String> limits) async {
    try {
      final directory = _directory ??= await getApplicationSupportDirectory();
      final file =
          File('${directory.path}${Platform.pathSeparator}told_limits');
      final told = await file.exists()
          ? (await file.readAsString()).split(',').toSet()
          : const <String>{};
      await file.writeAsString(limits.join(','));
      return limits.difference(told).isNotEmpty;
    } catch (error) {
      debugPrint('Limits of Android not kept: $error');
      return false;
    }
  }

  @visibleForTesting
  static void useDirectory(Directory? directory) => _directory = directory;
}

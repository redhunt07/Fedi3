/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:path_provider/path_provider.dart';

/// The last call that rang with a notification.
///
/// It is on the disk because the Android service starts anew each time the app
/// goes to the background, and would ring again for a call it already told of.
class RungCall {
  RungCall._();

  static Directory? _directory;

  /// Whether [callId] rang before. From now on it did.
  static Future<bool> again(String callId) async {
    try {
      final directory = _directory ??= await getApplicationSupportDirectory();
      final file = File('${directory.path}${Platform.pathSeparator}rung_call');
      if (await file.exists() && await file.readAsString() == callId) {
        return true;
      }
      await file.writeAsString(callId);
    } catch (error) {
      // Better to ring twice than not at all.
      debugPrint('[call] rung call not kept: $error');
    }
    return false;
  }

  @visibleForTesting
  static void useDirectory(Directory? directory) => _directory = directory;
}

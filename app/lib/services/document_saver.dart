/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/services.dart';

/// Android's own "save as" page, which file_selector does not offer.
class DocumentSaver {
  DocumentSaver._();

  static const channel = MethodChannel('org.fedi3.client/document');

  /// False when the user went back without choosing a place.
  static Future<bool> save(
          {required String name, required String text}) async =>
      await channel.invokeMethod<bool>('save', {'name': name, 'text': text}) ??
      false;
}

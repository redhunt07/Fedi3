/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

/// What the page of a call asks of a locked phone.
///
/// [comesNow] says whether the notification of a call just opened the app.
List<String> recordOnLock({bool Function()? comesNow}) {
  const channel = MethodChannel('org.fedi3.client/call');
  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  final asked = <String>[];
  messenger.setMockMethodCallHandler(channel, (call) async {
    if (call.method.contains('Lock')) asked.add(call.method);
    return call.method == 'comesNow' ? comesNow?.call() : null;
  });
  addTearDown(() => messenger.setMockMethodCallHandler(channel, null));
  return asked;
}

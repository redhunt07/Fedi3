/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:fedi3/services/rung_call.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('a call rings once, also for a service that starts anew', () async {
    final dir = await Directory.systemTemp.createTemp('fedi3_rung_call_');
    RungCall.useDirectory(dir);
    addTearDown(() async {
      RungCall.useDirectory(null);
      await dir.delete(recursive: true);
    });
    expect(await RungCall.again('first'), isFalse);
    expect(await RungCall.again('first'), isTrue);
    expect(await RungCall.again('second'), isFalse);
  });

  test('a call rings when nothing can be written', () async {
    RungCall.useDirectory(Directory('/nowhere/at/all'));
    addTearDown(() => RungCall.useDirectory(null));
    expect(await RungCall.again('call'), isFalse);
    expect(await RungCall.again('call'), isFalse);
  });
}

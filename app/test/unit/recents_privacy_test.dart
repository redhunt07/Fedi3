/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:fedi3/services/app_lock.dart';
import 'package:fedi3/services/recents_privacy.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  final messenger =
      TestWidgetsFlutterBinding.ensureInitialized().defaultBinaryMessenger;
  late Directory dir;
  late AppLock lock;
  late List<Object?> calls;

  setUp(() {
    dir = Directory.systemTemp.createTempSync('fedi3-recents-');
    lock = AppLock(file: File('${dir.path}/lock.json'), iterations: 10);
    calls = [];
    messenger.setMockMethodCallHandler(RecentsPrivacy.channel, (call) async {
      calls.add((call.arguments as Map)['hidden']);
      return null;
    });
  });
  tearDown(() {
    messenger.setMockMethodCallHandler(RecentsPrivacy.channel, null);
    dir.deleteSync(recursive: true);
  });

  test('the picture in recent apps follows the PIN', () async {
    RecentsPrivacy(lock, android: true).start();
    await lock.setPin('2580');
    lock
      ..lock()
      ..unlock();
    lock.clear();
    await pumpEventQueue();
    expect(calls, [false, true, false]);
  });

  test('other systems are not asked', () async {
    RecentsPrivacy(lock, android: false).start();
    await lock.setPin('2580');
    await pumpEventQueue();
    expect(calls, isEmpty);
  });
}

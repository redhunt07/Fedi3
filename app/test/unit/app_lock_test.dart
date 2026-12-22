/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:fedi3/services/app_lock.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  late Directory dir;
  late File file;
  late DateTime now;

  setUp(() {
    dir = Directory.systemTemp.createTempSync('fedi3_lock_');
    file = File('${dir.path}/app_lock.json');
    now = DateTime(2026);
  });
  tearDown(() => dir.deleteSync(recursive: true));

  AppLock open() => AppLock(file: file, iterations: 10, now: () => now)..load();

  test('there is no lock until a PIN is chosen', () {
    final lock = open();
    expect(lock.enabled, isFalse);
    expect(lock.locked, isFalse);
    lock.lock();
    expect(lock.locked, isFalse);
  });

  test('starts locked and opens only with the PIN', () async {
    final first = open();
    await first.setPin('2580');
    expect(first.locked, isFalse);

    final lock = open();
    expect(lock.locked, isTrue);
    expect(lock.pinLength, 4);
    expect(lock.enabledOnDisk, isTrue);
    expect(await lock.check('2581'), PinCheck.wrong);
    expect(lock.locked, isTrue);
    expect(await lock.check('2580'), PinCheck.ok);
    lock.unlock();
    expect(lock.locked, isFalse);
  });

  test('the file does not contain the PIN and is private', () async {
    await open().setPin('73915');
    expect(file.readAsStringSync(), isNot(contains('73915')));
    if (!Platform.isWindows) {
      expect(file.statSync().mode & 0x3f, 0);
    }
  });

  test('refuses PINs that are too short, too long or not numeric', () async {
    for (final pin in ['123', '123456789', '12a4', '']) {
      await expectLater(open().setPin(pin), throwsArgumentError);
    }
    expect(file.existsSync(), isFalse);
  });

  test('wrong attempts slow down the next ones, also after a restart',
      () async {
    await open().setPin('2580');
    for (var i = 0; i < 5; i++) {
      expect(await open().check('0000'), PinCheck.wrong);
    }
    expect(open().waitTime, const Duration(seconds: 30));
    // Not even the right PIN during the wait.
    expect(await open().check('2580'), PinCheck.wait);

    now = now.add(const Duration(seconds: 31));
    expect(await open().check('0000'), PinCheck.wrong);
    expect(open().waitTime, const Duration(seconds: 60));

    now = now.add(const Duration(seconds: 61));
    expect(await open().check('2580'), PinCheck.ok);
    expect(open().waitTime, Duration.zero);
    expect(await open().check('0000'), PinCheck.wrong);
    expect(open().waitTime, Duration.zero);
  });

  test('changing the PIN keeps the other choices', () async {
    final lock = open();
    await lock.setPin('2580');
    lock.setTimeoutMinutes(15);
    lock.setBiometric(true);
    await lock.setPin('135790');
    final again = open();
    expect(again.timeoutMinutes, 15);
    expect(again.biometric, isTrue);
    expect(again.pinLength, 6);
    expect(await again.check('2580'), PinCheck.wrong);
    expect(await again.check('135790'), PinCheck.ok);
  });

  test('an unreadable file does not lock the user out', () {
    file.writeAsStringSync('{broken');
    expect(open().enabled, isFalse);
  });

  test('turning it off removes the file', () async {
    final lock = open();
    await lock.setPin('2580');
    lock.clear();
    expect(file.existsSync(), isFalse);
    expect(lock.enabled, isFalse);
  });

  test('the default cost runs off the interface and still verifies', () async {
    final lock = AppLock(file: file)..load();
    await lock.setPin('2580');
    expect(await lock.check('2580'), PinCheck.ok);
    expect(await lock.check('2581'), PinCheck.wrong);
  });
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter_test/flutter_test.dart';

import 'package:fedi3/services/background_wake.dart';

void main() {
  final messenger =
      TestWidgetsFlutterBinding.ensureInitialized().defaultBinaryMessenger;

  test('the service is told when it has nothing it may show', () async {
    final asked = <Object?>[];
    messenger.setMockMethodCallHandler(BackgroundWake.channel, (call) async {
      asked.add((call.arguments as Map)['silent']);
      return asked.last;
    });
    addTearDown(
        () => messenger.setMockMethodCallHandler(BackgroundWake.channel, null));
    expect(await BackgroundWake.finish(), isFalse);
    expect(await BackgroundWake.finish(silent: true), isTrue);
    expect(asked, [false, true]);
  });
}

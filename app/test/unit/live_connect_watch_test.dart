/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/services/live_connect_watch.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  final start = DateTime(2026);
  DateTime after(int seconds) => start.add(Duration(seconds: seconds));

  test('an attempt that never connects is repeated', () {
    final watch = LiveConnectWatch()..started(start);
    expect(watch.retryDue(after(9)), isFalse);
    expect(watch.retryDue(after(10)), isTrue);
    watch.started(after(10));
    expect(watch.retryDue(after(11)), isFalse);
  });

  test('a connected viewer is left alone until the connection fails', () {
    final watch = LiveConnectWatch()
      ..started(start)
      ..connected();
    expect(watch.retryDue(after(600)), isFalse);
    watch.failed();
    expect(watch.retryDue(after(601)), isTrue);
  });

  test('a quick failure does not cause a burst of joins', () {
    final watch = LiveConnectWatch()
      ..started(start)
      ..failed();
    expect(watch.retryDue(after(1)), isFalse);
    expect(watch.retryDue(after(2)), isTrue);
  });
}

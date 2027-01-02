/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';

import '../support/fake_core.dart';
import '../support/test_config.dart';

void main() {
  late int all;
  late int unread;

  setUp(() {
    all = 0;
    unread = 0;
    useTempStores(Directory.systemTemp.createTempSync('fedi3_unread_'));
  });

  test('a message tells only who shows the unread counters', () async {
    final app = buildTestAppState(core: FakeCoreRuntime())
      ..addListener(() => all++)
      ..unreadChanges.addListener(() => unread++);
    addTearDown(app.dispose);

    app.incrementUnreadChats();
    app.incrementUnreadNotifications();
    app.clearUnreadChats();
    await app.updatePrefs((prefs) => prefs.copyWith(
        lastChatSeenMs: 5,
        lastNotificationsSeenMs: 6,
        chatThreadSeenMs: const {'thread': 7}));
    expect(app.prefs.lastChatSeenMs, 5);
    expect((all, unread), (0, 4));

    await app.updatePrefs(
        (prefs) => prefs.copyWith(lastChatSeenMs: 8, mediaMuted: true));
    expect((all, unread), (1, 5), reason: 'a setting concerns everybody');
  });
}

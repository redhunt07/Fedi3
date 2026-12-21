/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/ui/widgets/note_card.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('reply targets are shown as handles, not raw URLs', () {
    expect(replyTargetLabel('https://mastodon.social/users/bob/statuses/1'),
        '@bob@mastodon.social');
    expect(replyTargetLabel('https://mastodon.social/@bob/1'),
        '@bob@mastodon.social');
    expect(replyTargetLabel('https://misskey.io/notes/9abc'), 'misskey.io');
    expect(replyTargetLabel('not a url'), 'not a url');
  });
}

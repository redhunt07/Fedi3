/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/l10n/gen/app_localizations_it.dart';
import 'package:fedi3/model/chat_link.dart';
import 'package:fedi3/model/chat_models.dart';
import 'package:fedi3/ui/utils/chat_notice.dart';
import 'package:flutter_test/flutter_test.dart';

const _anna = 'https://a.test/users/anna';
const _bruno = 'https://b.test/users/bruno';

void main() {
  test('an invitation link is read also inside a message', () {
    final link = ChatLink.tryParse('Join us: '
        'fedi3://chat/urn%3Afedi3%3Achat%3Aabc1'
        '?by=${Uri.encodeQueryComponent(_anna)}'
        '&by=${Uri.encodeQueryComponent(_bruno)}&key=secret');
    expect(link!.threadId, 'urn:fedi3:chat:abc1');
    expect(link.key, 'secret');
    expect(link.by, [_anna, _bruno]);
    expect(link.complete, isTrue);
  });

  test('links that let nobody in are told apart', () {
    final old = ChatLink.tryParse('fedi3://chat/urn%3Afedi3%3Achat%3Aabc1');
    expect(old!.complete, isFalse);
    for (final raw in [
      'https://a.test/chat',
      'fedi3://chat/urn%3Afedi3%3Achat%3Adm%3Aabc',
      'fedi3://chat/%ZZ',
      'fedi3://note/abc',
    ]) {
      expect(ChatLink.tryParse(raw), isNull, reason: raw);
    }
  });

  test('a notice says who did what to whom', () {
    String? words(String sender, Map<String, dynamic> payload) => chatNotice(
          AppLocalizationsIt(),
          ChatPayload.fromJson({'op': 'system', ...payload}),
          sender: sender,
          self: _anna,
          nameOf: (actor) => actor == _bruno ? 'Bruno' : 'Anna',
        );
    expect(
        words(_anna, {
          'action': 'add_member',
          'targets': [_bruno],
        }),
        'Hai aggiunto Bruno');
    expect(words(_bruno, {'action': 'rename', 'title': 'Gita'}),
        'Bruno ha rinominato il gruppo in “Gita”');
    // A notice of an older version, without names.
    expect(words(_bruno, {'action': 'add_member'}), isNotNull);
    expect(words(_bruno, {'action': 'unknown'}), isNull);
  });
}

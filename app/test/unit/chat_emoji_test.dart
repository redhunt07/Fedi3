/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/model/chat_models.dart';
import 'package:fedi3/ui/widgets/custom_emoji_text.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('a chat message carries the custom emoji it names', () {
    final payload = ChatPayload.fromJson(jsonDecode('{'
        '"op":"message","text":"ciao :blobcat:",'
        '"emojis":[{"name":":blobcat:","url":"https://a.test/blobcat.png"}]'
        '}') as Map<String, dynamic>);
    expect(payload.emojis[':blobcat:'], 'https://a.test/blobcat.png');
  });

  test('a message without emoji has an empty map, old messages still parse',
      () {
    final payload = ChatPayload.fromJson(
        jsonDecode('{"op":"message","text":"ciao"}') as Map<String, dynamic>);
    expect(payload.emojis, isEmpty);
  });

  test('resolved returns only the shortcodes the text uses', () {
    const map = {
      ':blobcat:': 'https://a.test/blobcat.png',
      ':unused:': 'https://a.test/unused.png',
    };
    expect(CustomEmojiText.resolved('hi :blobcat: there', map),
        {':blobcat:': 'https://a.test/blobcat.png'});
    expect(CustomEmojiText.has('nothing here', map), isFalse);
    expect(CustomEmojiText.has(':blobcat:', map), isTrue);
  });
}

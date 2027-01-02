/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'mfm_codec.dart';

/// A piece of a chat message: plain text, a web address or a named account.
sealed class ChatTextPart {
  const ChatTextPart(this.text);

  /// As it was written.
  final String text;
}

class PlainPart extends ChatTextPart {
  const PlainPart(super.text);
}

class LinkPart extends ChatTextPart {
  const LinkPart(super.text);

  String get url => text.startsWith(RegExp('http', caseSensitive: false))
      ? text
      : 'https://$text';
}

/// `@name@server`, or `@name` with an empty [host].
class MentionPart extends ChatTextPart {
  const MentionPart(super.text, this.username, this.host);

  final String username;
  final String host;
}

// An `@` in the middle of a word is an e-mail address, not a mention.
final _token = RegExp(
  r'(https?://[^\s<>"]+'
  r'|(?<![\p{L}\p{N}_.@/-])www\.[^\s<>"./]+\.[^\s<>"]+)'
  r'|(?<![\p{L}\p{N}_.@/-])@([\p{L}\p{N}_](?:[\p{L}\p{N}_.-]*[\p{L}\p{N}_])?)'
  r'(?:@((?:[\p{L}\p{N}-]+\.)+\p{L}[\p{L}\p{N}-]*))?',
  unicode: true,
  caseSensitive: false,
);

/// Splits [text] in its pieces. Joined again they give [text] back.
List<ChatTextPart> parseChatText(String text) {
  final parts = <ChatTextPart>[];
  var last = 0;
  for (final m in _token.allMatches(text)) {
    final web = m[1];
    final part = web != null
        ? LinkPart(MfmCodec.splitAddress(web).$1)
        : MentionPart(m[0]!, m[2]!, (m[3] ?? '').toLowerCase());
    if (m.start > last) parts.add(PlainPart(text.substring(last, m.start)));
    parts.add(part);
    last = m.start + part.text.length;
  }
  if (last < text.length) parts.add(PlainPart(text.substring(last)));
  return parts;
}

/// The address whose card is shown with a message, or null.
String? chatPreviewAddress(String text) =>
    parseChatText(text).whereType<LinkPart>().firstOrNull?.url;

/// [text] with every `@name@server` cut to `@name`, for a line of preview.
String shortMentions(String text) => text.contains('@')
    ? parseChatText(text)
        .map((p) => p is MentionPart ? '@${p.username}' : p.text)
        .join()
    : text;

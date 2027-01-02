/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import '../core/core_api.dart';
import '../model/chat_models.dart';
import '../utils/chat_text.dart';
import 'link_preview_repository.dart';

/// Makes the card of the first page linked in a chat message.
///
/// Who writes makes it, and it travels encrypted with the message: who reads
/// shows it without contacting that site, which would otherwise learn when and
/// from where a private message is read.
class ChatLinkPreviewer {
  ChatLinkPreviewer._();

  /// A slow site must not hold the message, nor the ones after it.
  static const Duration patience = Duration(seconds: 4);

  static Future<ChatLinkPreview?> of(CoreApi api, String text) async {
    final url = chatPreviewAddress(text);
    if (url == null) return null;
    final clock = Stopwatch()..start();
    try {
      final page =
          await LinkPreviewRepository.instance.get(url).timeout(patience);
      if (page == null) return null;
      Map<String, dynamic>? image;
      final left = patience - clock.elapsed;
      if (page.imageUrl.isNotEmpty && !left.isNegative) {
        // Without the picture the card still has its words.
        image = await _picture(api, page.imageUrl)
            .timeout(left)
            .catchError((Object _) => null);
      }
      return ChatLinkPreview(
        url: url,
        title: page.title,
        description: page.description,
        site: page.siteName,
        image: image == null ? null : ChatAttachment.fromJson(image),
      );
    } catch (_) {
      return null; // The link itself is enough.
    }
  }

  static Future<Map<String, dynamic>?> _picture(CoreApi api, String url) async {
    final bytes = await LinkPreviewRepository.instance.picture(url);
    if (bytes == null) return null;
    // As the poster of a video: the core makes it small and encrypts it.
    return api.uploadChatMedia(
        bytes: bytes, filename: 'link.jpg', poster: true);
  }
}

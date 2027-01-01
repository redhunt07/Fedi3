/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:crypto/crypto.dart';

import '../../model/chat_models.dart';
import '../../model/core_config.dart';
import 'media_url.dart';

/// Files sent in chat are encrypted end to end: the address in the message
/// carries their key, and only the local core turns them back into a file.

const _localPath = '/_fedi3/chat/media/';

bool isEncryptedMediaReference(String url) => url.contains('#fedi3-e2e=');

/// True for an address that only works on this device. It must not be copied,
/// shared or opened in a browser: it contains the key of the file.
bool isPrivateMediaUrl(String url) =>
    Uri.tryParse(url.trim())?.path.startsWith(_localPath) ?? false;

/// Address of the picture of a group, empty without one.
String groupPhotoUrl(CoreConfig? cfg, ChatAttachment? photo) {
  if (cfg == null || photo == null) return '';
  return isEncryptedMediaReference(photo.url)
      ? encryptedMediaUrl(cfg, photo, mediaType: photo.mediaType)
      : resolveLocalMediaUrl(cfg, photo.url);
}

/// Local address of an encrypted [attachment].
///
/// Players and image widgets cannot send the internal token as a header on
/// every platform, so the address is signed with it (`chat_media.rs`).
String encryptedMediaUrl(
  CoreConfig cfg,
  ChatAttachment attachment, {
  required String mediaType,
}) {
  final src = attachment.url.trim();
  final preview = attachment.thumb?.trim() ?? '';
  final name = attachment.name?.trim() ?? '';
  final signature = Hmac(sha256, utf8.encode(cfg.internalToken.trim()))
      .convert(utf8.encode('fedi3-chat-media/v1\n$src\n$mediaType\n$preview'))
      .toString();
  return cfg.localBaseUri.replace(
    pathSegments: [
      ..._localPath.split('/').where((s) => s.isNotEmpty),
      name.isEmpty ? 'file' : name,
    ],
    queryParameters: {
      'src': src,
      'type': mediaType,
      if (preview.isNotEmpty) 'preview': preview,
      'sig': signature,
    },
  ).toString();
}

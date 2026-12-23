/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import '../../model/core_config.dart';
import 'chat_media_url.dart';

String resolveLocalMediaUrl(CoreConfig? cfg, String url) {
  final raw = url.trim();
  if (cfg == null || raw.isEmpty) return raw;
  final base = cfg.publicBaseUrl.trim();
  if (base.isEmpty) return raw;
  final baseTrim = base.replaceAll(RegExp(r"/+$"), "");
  final prefix = '$baseTrim/users/${cfg.username}/media/';
  if (!raw.startsWith(prefix)) return raw;
  final localBase = cfg.localBaseUri.toString().replaceAll(RegExp(r"/+$"), "");
  return '$localBase/users/${cfg.username}/media/${raw.substring(prefix.length)}';
}

/// Whether [url] is a file stored by a Fedi3 core or relay.
bool isFedi3MediaUrl(String url) =>
    isPrivateMediaUrl(url) ||
    RegExp(r'/users/[^/]+/media/[^/]+$')
        .hasMatch(Uri.tryParse(url.trim())?.path ?? '');

/// Ask a Fedi3 core or relay for the derived feed/chat preview of an image.
///
/// The preview is generated once on upload and is much smaller than the
/// original. Addresses of other servers stay as they are: they have no such
/// preview, and one more parameter makes a signed address invalid.
String thumbUrl(String url) {
  final raw = url.trim();
  final uri = Uri.tryParse(raw);
  if (uri == null ||
      (uri.scheme != 'http' && uri.scheme != 'https') ||
      !isFedi3MediaUrl(raw)) {
    return raw;
  }
  return uri.replace(queryParameters: {
    ...uri.queryParameters,
    'thumb': '1',
  }).toString();
}

/// First frame of a video, if its server has one: asking another server would
/// download the whole video as if it were a picture.
String? videoPosterUrl(String url) =>
    isFedi3MediaUrl(url) ? thumbUrl(url) : null;

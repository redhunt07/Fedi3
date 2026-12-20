/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:typed_data';

import 'package:mime/mime.dart';

import '../core/core_api.dart';
import 'video_poster_service.dart';

/// Uploads media and, for videos, the first-frame poster that feed and chat
/// tiles serve as `?thumb=1`.
class MediaUploadService {
  MediaUploadService._();

  static Future<Map<String, dynamic>> upload(
    CoreApi api, {
    required Uint8List bytes,
    required String filename,
  }) async {
    final response = await api.uploadMedia(bytes: bytes, filename: filename);
    final id = (response['id'] as String?)?.trim() ?? '';
    final mime = lookupMimeType(filename) ?? '';
    if (id.isNotEmpty && mime.startsWith('video/')) {
      final poster = await VideoPosterService.instance.posterForBytes(bytes);
      if (poster != null && poster.isNotEmpty) {
        try {
          await api.uploadMediaPoster(mediaId: id, bytes: poster);
        } catch (_) {
          // A missing poster is cosmetic; the player still shows a frame.
        }
      }
    }
    return response;
  }
}

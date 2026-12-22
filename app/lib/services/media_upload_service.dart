/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:typed_data';

import 'package:mime/mime.dart';

import '../core/core_api.dart';
import '../model/chat_models.dart';
import '../model/ui_prefs.dart';
import 'photo_converter.dart';
import 'video_compressor.dart';
import 'video_poster_service.dart';

/// Uploads media and, for videos, the first-frame poster that feed and chat
/// tiles serve as `?thumb=1`.
class MediaUploadService {
  MediaUploadService._();

  /// Largest file the core accepts.
  static const int maxBytes = 20 * 1024 * 1024;

  /// The choice made in the settings; [AppState] keeps it up to date.
  static MediaQuality quality = MediaQuality.standard;

  static String _rename(String filename, String extension) {
    final dot = filename.lastIndexOf('.');
    return '${dot > 0 ? filename.substring(0, dot) : filename}.$extension';
  }

  /// Converts videos, and photos in formats that few platforms show, before they
  /// are sent. Other files are returned as they are.
  static Future<(Uint8List, String)> _prepare(
      Uint8List bytes, String filename) async {
    if ((lookupMimeType(filename) ?? '').startsWith('video/')) {
      final video = await VideoCompressor.compress(bytes,
          quality: quality, maxBytes: maxBytes);
      if (video != null) {
        bytes = video;
        filename = _rename(filename, 'mp4');
      }
    } else if (PhotoConverter.handles(bytes)) {
      final photo = await PhotoConverter.toJpeg(bytes, quality: quality);
      if (photo != null) {
        bytes = photo;
        filename = _rename(filename, 'jpg');
      }
    }
    if (bytes.length > maxBytes) throw const MediaTooLargeException();
    return (bytes, filename);
  }

  static Future<Map<String, dynamic>> upload(
    CoreApi api, {
    required Uint8List bytes,
    required String filename,
    bool convert = true,
  }) async {
    if (convert) (bytes, filename) = await _prepare(bytes, filename);
    final response = await api.uploadMedia(
        bytes: bytes, filename: filename, quality: quality.name);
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

  /// Uploads a chat file end-to-end encrypted, with an encrypted poster for a
  /// video. The result is the attachment to put in the message.
  static Future<Map<String, dynamic>> uploadChat(
    CoreApi api, {
    required Uint8List bytes,
    required String filename,
  }) async {
    (bytes, filename) = await _prepare(bytes, filename);
    final response = await api.uploadChatMedia(
        bytes: bytes, filename: filename, quality: quality.name);
    String? thumb = response['thumb'] as String?;
    if ((lookupMimeType(filename) ?? '').startsWith('video/')) {
      final poster = await VideoPosterService.instance.posterForBytes(bytes);
      if (poster != null && poster.isNotEmpty) {
        try {
          final stored = await api.uploadChatMedia(
              bytes: poster, filename: 'poster.jpg', poster: true);
          thumb = stored['url'] as String?;
        } catch (_) {
          // A missing poster is cosmetic; the player still shows a frame.
        }
      }
    }
    return ChatAttachment.fromJson({
      ...response,
      'name': filename,
      'thumb': thumb,
    }).toJson();
  }
}

/// The file is over [MediaUploadService.maxBytes], after conversion if any.
class MediaTooLargeException implements Exception {
  const MediaTooLargeException();

  @override
  String toString() => 'File over 20 MiB';
}

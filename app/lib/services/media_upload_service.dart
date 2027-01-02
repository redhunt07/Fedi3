/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:typed_data';
import 'dart:ui' as ui;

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

  /// Largest animated picture of a profile: everybody who opens the page
  /// downloads it.
  static const int maxAnimationBytes = 10 * 1024 * 1024;

  /// Throws [AnimationTooLargeException] for an animation over
  /// [maxAnimationBytes]. A still picture is made smaller on upload instead.
  static Future<void> checkAnimation(Uint8List bytes) async {
    if (bytes.length <= maxAnimationBytes) return;
    final ui.Codec codec;
    try {
      codec = await ui.instantiateImageCodec(bytes);
    } catch (_) {
      return; // Not readable here: the upload says why.
    }
    final animated = codec.frameCount > 1;
    codec.dispose();
    if (animated) throw const AnimationTooLargeException();
  }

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

  /// Throws [UnsupportedMediaException] when [bytes] are not a picture that the
  /// app can show. Only the header is read.
  static Future<void> _checkPicture(Uint8List bytes) async {
    ui.ImmutableBuffer? buffer;
    try {
      buffer = await ui.ImmutableBuffer.fromUint8List(bytes);
      (await ui.ImageDescriptor.encoded(buffer)).dispose();
    } catch (_) {
      throw const UnsupportedMediaException();
    } finally {
      buffer?.dispose();
    }
  }

  /// The core refuses pictures that it cannot decode.
  static Future<Map<String, dynamic>> _accepted(
      Future<Map<String, dynamic>> upload) async {
    try {
      return await upload;
    } on CoreApiException catch (e) {
      if (e.statusCode == 415) throw const UnsupportedMediaException();
      rethrow;
    }
  }

  /// With [picture] the file must be an image, as for the photo of a profile.
  static Future<Map<String, dynamic>> upload(
    CoreApi api, {
    required Uint8List bytes,
    required String filename,
    bool convert = true,
    bool picture = false,
  }) async {
    if (convert) (bytes, filename) = await _prepare(bytes, filename);
    if (picture) await _checkPicture(bytes);
    final response = await _accepted(api.uploadMedia(
        bytes: bytes, filename: filename, quality: quality.name));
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
  /// video. The result is the attachment to put in the message. [picture] as in
  /// [upload].
  static Future<Map<String, dynamic>> uploadChat(
    CoreApi api, {
    required Uint8List bytes,
    required String filename,
    bool picture = false,
  }) async {
    (bytes, filename) = await _prepare(bytes, filename);
    if (picture) await _checkPicture(bytes);
    final response = await _accepted(api.uploadChatMedia(
        bytes: bytes, filename: filename, quality: quality.name));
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

/// The animated picture is over [MediaUploadService.maxAnimationBytes].
class AnimationTooLargeException implements Exception {
  const AnimationTooLargeException();

  @override
  String toString() => 'Animation over 10 MiB';
}

/// The format of the file is not supported, or its content is damaged.
class UnsupportedMediaException implements Exception {
  const UnsupportedMediaException();

  @override
  String toString() => 'Unsupported or damaged file';
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:path_provider/path_provider.dart';

import '../model/ui_prefs.dart';
import 'mpv_video_converter.dart';

/// Converts videos to H.264 and AAC in MP4, the format every platform plays,
/// with the hardware codecs of the phone (`VideoCompressor.kt`) or, on Linux, with
/// [MpvVideoConverter].
class VideoCompressor {
  VideoCompressor._();

  static const MethodChannel channel = MethodChannel('org.fedi3.client/video');

  static bool get supported =>
      defaultTargetPlatform == TargetPlatform.android ||
      defaultTargetPlatform == TargetPlatform.linux;

  /// Percentage of the conversion in progress, null when there is none.
  static final ValueNotifier<int?> progress = ValueNotifier(null);

  static Future<void> _queue = Future.value();

  /// Returns the converted video, or null when [bytes] should be sent as they
  /// are: already light, or not readable by the device.
  static Future<Uint8List?> compress(
    Uint8List bytes, {
    required MediaQuality quality,
    required int maxBytes,
  }) {
    if (!supported) return Future.value();
    // Phones have few hardware encoders, and computers other work to do: one video at a time.
    final job = _queue.then((_) => _compress(bytes, quality, maxBytes));
    _queue = job.then<void>((_) {}, onError: (Object _) {});
    return job;
  }

  static Future<Uint8List?> _compress(
      Uint8List bytes, MediaQuality quality, int maxBytes) async {
    Directory? dir;
    progress.value = 0;
    channel.setMethodCallHandler((call) async {
      if (call.method == 'progress' && progress.value != null) {
        progress.value = call.arguments as int;
      }
    });
    try {
      dir = await (await getTemporaryDirectory()).createTemp('fedi3-video');
      final input = File('${dir.path}/input');
      final output = File('${dir.path}/output.mp4');
      await input.writeAsBytes(bytes);
      final high = quality == MediaQuality.high;
      final shortSide = high ? 1080 : 720;
      final bitrate = high ? 5000000 : 2500000;
      final converted = defaultTargetPlatform == TargetPlatform.linux
          ? await MpvVideoConverter.convert(
              input: input.path,
              output: output.path,
              shortSide: shortSide,
              bitrate: bitrate,
              maxBytes: maxBytes,
              onProgress: (percent) => progress.value = percent,
            )
          : await channel.invokeMethod<bool>('compress', {
              'input': input.path,
              'output': output.path,
              'shortSide': shortSide,
              'bitrate': bitrate,
              'maxBytes': maxBytes,
            });
      return converted == true ? await output.readAsBytes() : null;
    } on PlatformException catch (e) {
      debugPrint('video not converted: ${e.code} ${e.message ?? ''}');
      return null;
    } on MissingPluginException {
      return null;
    } finally {
      progress.value = null;
      try {
        await dir?.delete(recursive: true);
      } on FileSystemException {
        // The system clears the cache folder.
      }
    }
  }
}

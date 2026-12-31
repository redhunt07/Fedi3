/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:ffi';
import 'dart:io';
import 'dart:isolate';
import 'dart:math';

import 'package:ffi/ffi.dart';
import 'package:media_kit/generated/libmpv/bindings.dart';

import 'libmpv.dart';

/// Converts videos on Linux with libmpv, the library that already plays them in the
/// app: its encoding mode writes a file with the FFmpeg encoders of the system.
///
/// The rules are the same as in `VideoCompressor.kt`.
class MpvVideoConverter {
  MpvVideoConverter._();

  static const int _audioBitrate = 128000;
  static const int _minBitrate = 700000;

  /// Writes [output] and returns true, or returns false when the video should be
  /// sent as it is: already light, too long, or not readable.
  static Future<bool> convert({
    required String input,
    required String output,
    required int shortSide,
    required int bitrate,
    required int maxBytes,
    required void Function(int percent) onProgress,
  }) async {
    final port = ReceivePort();
    final updates = port.listen((percent) => onProgress(percent as int));
    try {
      return await _run(
          input, output, shortSide, bitrate, maxBytes, port.sendPort);
    } finally {
      await updates.cancel();
      port.close();
    }
  }

  // Apart from [convert], so that the isolate does not receive its variables.
  static Future<bool> _run(String input, String output, int shortSide,
          int bitrate, int maxBytes, SendPort progress) =>
      Isolate.run(() =>
          _convert(input, output, shortSide, bitrate, maxBytes, progress));

  static bool _convert(String input, String output, int shortSide, int bitrate,
      int maxBytes, SendPort progress) {
    final mpv = _open();
    if (mpv == null) return false;
    final source = _probe(mpv, input);
    if (source == null) return false;

    final size = File(input).lengthSync();
    // Smaller pictures need fewer bits.
    final scale = min(1.0, source.shortSide / shortSide);
    final wanted = max(_minBitrate, bitrate * scale * scale);
    if (source.compatible &&
        source.shortSide <= shortSide &&
        size * 8 / source.seconds <= wanted * 1.25 + _audioBitrate &&
        size <= maxBytes) {
      return false;
    }
    // Long videos get fewer bits so that they fit the upload limit.
    final fitting = maxBytes * 0.9 * 8 / source.seconds - _audioBitrate;
    if (fitting < _minBitrate) return false;
    final rate = min(wanted, fitting).round();

    final filters = [
      if (source.frameRate > 35) 'fps=30',
      if (source.shortSide > shortSide)
        "scale='if(gt(iw,ih),-2,$shortSide)':'if(gt(iw,ih),$shortSide,-2)'"
      else
        // H.264 needs even sizes.
        "scale='trunc(iw/2)*2':'trunc(ih/2)*2'",
      // HDR shows washed-out colors on most other devices and platforms.
      if (source.hdr)
        'zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,'
            'tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv',
      'format=yuv420p',
    ];
    // Some distributions only have the encoder by Cisco.
    for (final encoder in const ['libx264', 'libopenh264']) {
      final ended = _play(
        mpv,
        input,
        {
          'o': output,
          'of': 'mp4',
          'ofopts': 'movflags=+faststart',
          'ocopy-metadata': 'no',
          'ovc': encoder,
          'ovcopts': 'b=$rate,maxrate=${rate * 3 ~/ 2},bufsize=${rate * 2}'
              '${encoder == 'libx264' ? ',preset=fast,profile=high' : ''}',
          'oac': 'aac',
          'oacopts': 'b=$_audioBitrate',
          'audio-channels': 'stereo',
          'vf': 'lavfi=[${filters.join(',')}]',
        },
        onTick: (read) {
          final percent = double.tryParse(read('percent-pos') ?? '');
          if (percent != null) progress.send(percent.round().clamp(0, 100));
        },
      );
      if (!ended) continue;
      // When a filter or an encoder is missing, mpv leaves that track out.
      final result = _probe(mpv, output);
      if (result != null &&
          result.compatible &&
          result.audio == source.audio &&
          (result.seconds - source.seconds).abs() <=
              1 + source.seconds * 0.02) {
        return !source.compatible || File(output).lengthSync() < size;
      }
    }
    return false;
  }

  static MPV? _open() {
    // The names that media_kit tries, after the one the app plays with.
    for (final name in [
      if (loadedLibmpv() case final path?) path,
      if (Platform.environment['LIBMPV_LIBRARY_PATH'] case final path?) path,
      'libmpv.so',
      'libmpv.so.2',
      'libmpv.so.1',
    ]) {
      try {
        return MPV(DynamicLibrary.open(name));
      } on ArgumentError {
        continue;
      }
    }
    return null;
  }

  static _Source? _probe(MPV mpv, String path) {
    _Source? source;
    _play(mpv, path, const {'vo': 'null', 'ao': 'null', 'pause': 'yes'},
        onTick: (read) {
          double? number(String name) => double.tryParse(read(name) ?? '');
          final width = number('video-params/w');
          final height = number('video-params/h');
          final seconds = number('duration');
          if (width == null || height == null || seconds == null) return;
          final audio = read('audio-codec-name');
          source = _Source(
            shortSide: min(width, height).round(),
            seconds: max(0.1, seconds),
            frameRate: number('container-fps') ?? 0,
            hdr: const {'pq', 'hlg'}.contains(read('video-params/gamma')),
            audio: audio != null,
            compatible: read('video-format') == 'h264' &&
                (audio == null || audio == 'aac') &&
                _isMp4(path),
          );
        },
        until: () => source != null);
    return source;
  }

  static bool _isMp4(String path) {
    final file = File(path).openSync();
    try {
      final start = String.fromCharCodes(file.readSync(12));
      return start.length == 12 &&
          start.startsWith('ftyp', 4) &&
          !start.endsWith('qt  ');
    } finally {
      file.closeSync();
    }
  }

  /// Runs mpv on [path]. Returns true when it reached the end without errors.
  static bool _play(
    MPV mpv,
    String path,
    Map<String, String> options, {
    required void Function(String? Function(String) read) onTick,
    bool Function()? until,
  }) =>
      using((arena) {
        Pointer<Int8> text(String value) =>
            value.toNativeUtf8(allocator: arena).cast();
        final handle = mpv.mpv_create();
        if (handle == nullptr) return false;
        try {
          for (final option in {
            'config': 'no',
            'terminal': 'no',
            'ytdl': 'no',
            'hwdec': 'no',
            'sid': 'no',
            'audio-display': 'no',
            ...options,
          }.entries) {
            // Older versions lack some of them; the result is checked anyway.
            mpv.mpv_set_option_string(
                handle, text(option.key), text(option.value));
          }
          if (mpv.mpv_initialize(handle) < 0) return false;
          final command = arena<Pointer<Int8>>(3);
          command[0] = text('loadfile');
          command[1] = text(path);
          command[2] = nullptr;
          if (mpv.mpv_command(handle, command) < 0) return false;

          String? read(String name) {
            final value = mpv.mpv_get_property_string(handle, text(name));
            if (value == nullptr) return null;
            final result = value.cast<Utf8>().toDartString();
            mpv.mpv_free(value.cast());
            return result;
          }

          // A file that never starts, or a stuck decoder, must not block the upload.
          final idle = Stopwatch()..start();
          String? position;
          while (idle.elapsed < const Duration(seconds: 30)) {
            final event = mpv.mpv_wait_event(handle, 0.25).ref;
            if (event.event_id == mpv_event_id.MPV_EVENT_END_FILE) {
              return event.data.cast<mpv_event_end_file>().ref.reason ==
                  mpv_end_file_reason.MPV_END_FILE_REASON_EOF;
            }
            if (event.event_id == mpv_event_id.MPV_EVENT_SHUTDOWN) return false;
            onTick(read);
            if (until?.call() ?? false) return true;
            final now = read('time-pos');
            if (now != position) {
              position = now;
              idle.reset();
            }
          }
          return false;
        } finally {
          // Also completes the file.
          mpv.mpv_terminate_destroy(handle);
        }
      });
}

class _Source {
  const _Source({
    required this.shortSide,
    required this.seconds,
    required this.frameRate,
    required this.hdr,
    required this.audio,
    required this.compatible,
  });

  final int shortSide;
  final double seconds;
  final double frameRate;
  final bool hdr;
  final bool audio;

  /// Already in the format every platform plays.
  final bool compatible;
}

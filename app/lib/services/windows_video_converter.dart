/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:ffi';
import 'dart:isolate';

import 'package:ffi/ffi.dart';

typedef _ConvertNative = Int32 Function(
    Pointer<Utf16>, Pointer<Utf16>, Int32, Int32, Int64, Pointer<Int32>);
typedef _Convert = int Function(
    Pointer<Utf16>, Pointer<Utf16>, int, int, int, Pointer<Int32>);

/// Converts videos with the codecs of Windows (`windows/runner/video_converter.cpp`).
class WindowsVideoConverter {
  WindowsVideoConverter._();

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
    final percent = calloc<Int32>();
    final timer = Timer.periodic(const Duration(milliseconds: 250),
        (_) => onProgress(percent.value.clamp(0, 100)));
    try {
      final result = await _run(
          input, output, shortSide, bitrate, maxBytes, percent.address);
      return result == 1;
    } on ArgumentError {
      // The function is missing from the executable.
      return false;
    } finally {
      timer.cancel();
      calloc.free(percent);
    }
  }

  // Apart from [convert], so that the isolate does not receive its variables.
  static Future<int> _run(String input, String output, int shortSide,
          int bitrate, int maxBytes, int percent) =>
      Isolate.run(() => using((arena) {
            final convert = DynamicLibrary.executable()
                .lookupFunction<_ConvertNative, _Convert>(
                    'fedi3_convert_video');
            return convert(
              input.toNativeUtf16(allocator: arena),
              output.toNativeUtf16(allocator: arena),
              shortSide,
              bitrate,
              maxBytes,
              Pointer.fromAddress(percent),
            );
          }));
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/widgets.dart';
import 'package:media_kit/media_kit.dart';
import 'package:media_kit_video/media_kit_video.dart';
import 'video_player.dart';

/// Extracts the first frame of a video as a JPEG poster.
///
/// The poster is uploaded next to the original media so feed and chat tiles
/// can show a cheap static preview instead of keeping a player alive (and
/// instead of showing a black rectangle). Generation is best-effort: when the
/// platform decoder cannot take a screenshot the upload still succeeds and the
/// tile falls back to the paused player poster.
/// Output settings of the hidden poster player: software decoding, because
/// the hidden output has no surface for a hardware decoder.
const VideoControllerConfiguration posterVideoConfiguration =
    VideoControllerConfiguration(enableHardwareAcceleration: false);

class VideoPosterService {
  VideoPosterService._();

  static final VideoPosterService instance = VideoPosterService._();

  Future<Uint8List?> posterForBytes(
    Uint8List bytes, {
    Duration timeout = const Duration(seconds: 10),
  }) async {
    Player? player;
    try {
      player = createVideoPlayer();
      // A video output is required for mpv screenshots on every platform.
      // Decode in software: this output has no surface, and Android's
      // MediaCodec decoder crashed natively (SIGSEGV in libmpv while
      // opening the WebM/VP8 parts of a live replay) without one.
      VideoController(
        player,
        configuration: posterVideoConfiguration,
      );
      // VideoController initializes on the next frame.
      WidgetsBinding.instance.scheduleFrame();
      try {
        await WidgetsBinding.instance.endOfFrame.timeout(
          const Duration(seconds: 2),
        );
      } catch (_) {
        // The frame may already be scheduled; continue anyway.
      }

      final media = await Media.memory(bytes);
      final width = player.stream.width
          .firstWhere((value) => value != null && value > 0)
          .timeout(timeout);
      // Attach both error handlers immediately: if open fails, the width
      // timeout must not become an unhandled asynchronous error later.
      await Future.wait<void>([
        player.open(media, play: false).timeout(timeout),
        width.then<void>((_) {}),
      ], eagerError: true);
      // Frame zero is often black (fade-in, encoder priming). Take a frame a
      // little into the clip: a tenth of its length, at most one second.
      final duration = player.state.duration;
      var at = duration ~/ 10;
      if (at > const Duration(seconds: 1)) at = const Duration(seconds: 1);
      await player.seek(at);
      await player.play();
      await Future<void>.delayed(const Duration(milliseconds: 250));
      await player.pause();
      return await player.screenshot(format: 'image/jpeg').timeout(timeout);
    } catch (_) {
      return null;
    } finally {
      try {
        await player?.dispose();
      } catch (_) {
        // Ignore teardown races.
      }
    }
  }
}

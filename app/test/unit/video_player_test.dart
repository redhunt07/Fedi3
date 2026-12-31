/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

@TestOn('linux')
library;

import 'dart:io';

import 'package:fedi3/services/video_player.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:media_kit/media_kit.dart';

/// Runs the real libmpv, which the app needs on Linux anyway.
void main() {
  Media fixture(String name) =>
      Media(File('test/fixtures/$name').absolute.path);

  // libmpv now and then never comes back when a player is closed, or given
  // another file, in the middle of an opening. It blocks inside native code, so
  // no test timeout can end it and the whole run of tests is held. Close or
  // reuse a player at rest only.
  Future<void> atRest(Player player) async {
    for (var i = 0; i < 400 && player.state.duration == Duration.zero; i++) {
      await Future<void>.delayed(const Duration(milliseconds: 50));
    }
  }

  test('a portrait phone video reaches the renderer already turned', () async {
    MediaKit.ensureInitialized();
    final player = createVideoPlayer();
    // Also when an expectation fails, which is when the file is still opening.
    addTearDown(() async {
      await atRest(player);
      debugPrint('video_player_test: closing the player');
      await player.dispose();
      debugPrint('video_player_test: player closed');
    });
    final native = player.platform! as NativePlayer;
    // The null output decodes the video without a window.
    await native.setProperty('vid', 'auto');

    Future<(String, String, String)> shown() async => (
          await native.getProperty('video-out-params/w'),
          await native.getProperty('video-out-params/h'),
          await native.getProperty('video-out-params/rotate'),
        );
    // A busy CI runner can take much longer than a desktop to show a frame.
    Future<void> expectShown((String, String, String) wanted) async {
      for (var i = 0; i < 400 && await shown() != wanted; i++) {
        await Future<void>.delayed(const Duration(milliseconds: 50));
      }
      expect(await shown(), wanted);
    }

    // 320x240 with a rotation of 90 degrees: libmpv aborts the process when its
    // software renderer receives one.
    debugPrint('video_player_test: opening the rotated video');
    await player.open(fixture('rotated_60fps.mov'), play: false);
    await expectShown(('240', '320', '0'));
    debugPrint('video_player_test: rotated video shown');
    await atRest(player);
    // The filter does not stay for the next video.
    debugPrint('video_player_test: opening the second video');
    await player.open(fixture('portrait_50fps.webm'), play: false);
    await expectShown(('161', '240', '0'));
    debugPrint('video_player_test: second video shown');
  }, timeout: const Timeout(Duration(minutes: 2)));

  test('drawing does not wait, and sound never goes through SDL', () async {
    MediaKit.ensureInitialized();
    final player = createVideoPlayer();
    addTearDown(player.dispose);
    await player.open(fixture('portrait_50fps.webm'), play: false);
    final native = player.platform! as NativePlayer;
    Future<double?> offset() async =>
        double.tryParse(await native.getProperty('video-timing-offset'));
    for (var i = 0; i < 100 && await offset() != 0; i++) {
      await Future<void>.delayed(const Duration(milliseconds: 50));
    }
    expect(await offset(), 0);
    // SDL is one for the whole process: several players in it crash the app.
    final sound = await native.getProperty('ao');
    expect(sound, contains('pulse'));
    expect(sound, isNot(contains('sdl')));
    // The option is set before the file is read, so the test could end in the
    // middle of the opening.
    await atRest(player);
  }, timeout: const Timeout(Duration(minutes: 2)));

  test('a file without video or sound is reported', () async {
    MediaKit.ensureInitialized();
    final folder = Directory.systemTemp.createTempSync();
    addTearDown(() => folder.deleteSync(recursive: true));
    // Subtitles, as some pages give in place of their video.
    final file = File('${folder.path}/a.vtt')
      ..writeAsStringSync('WEBVTT\n\n00:01.000 --> 00:04.000\nHello\n');
    final player = createVideoPlayer();
    addTearDown(player.dispose);
    final failure = playbackFailures(player).first;
    await player.open(Media(file.path));
    await failure.timeout(const Duration(seconds: 10));
  });

  test('the NVIDIA driver is recognized', () {
    final root = Directory.systemTemp.createTempSync();
    addTearDown(() => root.deleteSync(recursive: true));
    expect(hasNvidiaDriver(root: root.path), isFalse);
    File('${root.path}/proc/driver/nvidia/version').createSync(recursive: true);
    expect(hasNvidiaDriver(root: root.path), isTrue);
  });

  test('the filter follows the rotation of the file', () {
    expect(rotationFilter(0), isEmpty);
    expect(rotationFilter(90), contains('transpose=clock'));
    expect(rotationFilter(180), contains('hflip,vflip'));
    expect(rotationFilter(-90), contains('transpose=cclock'));
  });
}

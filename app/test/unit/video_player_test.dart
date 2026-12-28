/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

@TestOn('linux')
library;

import 'dart:io';

import 'package:fedi3/services/video_player.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:media_kit/media_kit.dart';

/// Runs the real libmpv, which the app needs on Linux anyway.
void main() {
  Media fixture(String name) =>
      Media(File('test/fixtures/$name').absolute.path);

  test('a portrait phone video reaches the renderer already turned', () async {
    MediaKit.ensureInitialized();
    final player = createVideoPlayer();
    addTearDown(player.dispose);
    final native = player.platform! as NativePlayer;
    // The null output decodes the video without a window.
    await native.setProperty('vid', 'auto');

    Future<(String, String, String)> shown() async => (
          await native.getProperty('video-out-params/w'),
          await native.getProperty('video-out-params/h'),
          await native.getProperty('video-out-params/rotate'),
        );
    Future<void> expectShown((String, String, String) wanted) async {
      for (var i = 0; i < 100 && await shown() != wanted; i++) {
        await Future<void>.delayed(const Duration(milliseconds: 50));
      }
      expect(await shown(), wanted);
    }

    // 320x240 with a rotation of 90 degrees: libmpv aborts the process when its
    // software renderer receives one.
    await player.open(fixture('rotated_60fps.mov'), play: false);
    await expectShown(('240', '320', '0'));
    // The filter does not stay for the next video.
    await player.open(fixture('portrait_50fps.webm'), play: false);
    await expectShown(('161', '240', '0'));
  });

  test('drawing a frame does not wait for its time', () async {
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
    // The option is set before the file is read, so the test could end, and close
    // the player, in the middle of the opening: libmpv now and then never came back
    // from that and held the whole run of tests. Close a player at rest.
    for (var i = 0; i < 100 && player.state.duration == Duration.zero; i++) {
      await Future<void>.delayed(const Duration(milliseconds: 50));
    }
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

  test('the filter follows the rotation of the file', () {
    expect(rotationFilter(0), isEmpty);
    expect(rotationFilter(90), contains('transpose=clock'));
    expect(rotationFilter(180), contains('hflip,vflip'));
    expect(rotationFilter(-90), contains('transpose=cclock'));
  });
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:fedi3/model/chat_models.dart';
import 'package:fedi3/services/voice/video_capture.dart';
import 'package:fedi3/services/voice/voice_player.dart';
import 'package:fedi3/services/voice/waveform.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_camera.dart';
import '../support/fake_voice.dart';

void main() {
  group('Waveform', () {
    test('sums up any number of samples', () {
      for (final count in [1, 7, 48, 49, 5000]) {
        final text = Waveform.encode(List.filled(count, 0.5));
        expect(text, 'f' * Waveform.bars, reason: '$count samples');
      }
      expect(Waveform.encode(const []), '');
      expect(Waveform.encode(List.filled(60, 0)), '0' * Waveform.bars);
      final rising = Waveform.decode(
          Waveform.encode([for (var i = 0; i < 480; i++) i / 480]));
      expect(rising.first, lessThan(0.1));
      expect(rising.last, 1);
    });

    test('refuses what another person can write', () {
      expect(Waveform.decode(null), isEmpty);
      expect(Waveform.decode('hello'), isEmpty);
      expect(Waveform.decode('f' * 100000), isEmpty);
    });

    test('knows silence', () {
      expect(Waveform.loudness(double.negativeInfinity), 0);
      expect(Waveform.loudness(-160), 0);
      expect(Waveform.loudness(0), 1);
    });
  });

  test('the details of a note survive in the attachment', () {
    const json = {
      'id': '1',
      'url': 'https://a.test/1',
      'mediaType': 'audio/mp4',
      'note': true,
      'durationMs': 2500,
      'waveform': '0f',
    };
    final attachment = ChatAttachment.fromJson(json);
    expect(attachment.toJson(), json);
    expect(attachment.duration, const Duration(milliseconds: 2500));
    expect(ChatAttachment.fromJson(const {'durationMs': -1}).duration, isNull);
  });

  group('VoicePlayer', () {
    test('plays one message at a time and goes on with the next', () async {
      final engine = useFakeVoicePlayer();
      final player = VoicePlayer.instance;
      player.next = (url) => url == 'a' ? 'b' : null;

      await player.toggle('a');
      expect(engine.calls, ['open a', 'speed 1.0', 'play']);
      expect(player.playing, isTrue);
      await player.toggle('a');
      expect(player.playing, isFalse);
      await player.toggle('a');

      engine.complete();
      await pumpEventQueue();
      expect(player.isCurrent('b'), isTrue);
      expect(player.playing, isTrue);
      engine.complete();
      await pumpEventQueue();
      expect(player.url, isNull);
    });

    test('keeps the speed for the messages that follow', () async {
      final engine = useFakeVoicePlayer();
      final player = VoicePlayer.instance;
      await player.toggle('a');
      await player.nextSpeed();
      await player.toggle('b');
      expect(engine.calls.sublist(3),
          ['speed 1.5', 'open b', 'speed 1.5', 'play']);
      await player.nextSpeed();
      await player.nextSpeed();
      expect(player.speed, 1);
    });

    test('seeks when the length is known', () async {
      final engine = useFakeVoicePlayer();
      final player = VoicePlayer.instance;
      await player.toggle('a');
      await player.seek(0.5);
      expect(engine.calls, isNot(contains(startsWith('seek'))));
      engine.at(Duration.zero, const Duration(seconds: 10));
      await player.seek(0.5);
      expect(engine.calls.last, 'seek 5');
    });

    test('a message that failed can be tried again', () async {
      final engine = useFakeVoicePlayer()..failures = 1;
      final player = VoicePlayer.instance;
      await player.toggle('a');
      expect(player.failed, 'a');
      expect(player.loading, isFalse);
      await player.toggle('a');
      expect(player.failed, isNull);
      expect(player.playing, isTrue);
      await player.stop();
      expect(engine.calls.last, 'dispose');
    });
  });

  group('CameraVideoCapture', () {
    TestWidgetsFlutterBinding.ensureInitialized();

    test('returns the recording and leaves no file', () async {
      final camera = useFakeCamera();
      final capture = CameraVideoCapture();
      await capture.start();
      expect(await capture.stop(), [1, 2, 3]);
      await capture.dispose();
      expect(camera.calls, ['start', 'stop', 'dispose']);
      expect(camera.folder.listSync(), isEmpty);
    });

    test('thrown away while it starts, it ends the recording first', () async {
      final camera = useFakeCamera()..firstPicture = Completer();
      final capture = CameraVideoCapture();
      final started = capture.start();
      await pumpEventQueue();
      final disposed = capture.dispose();
      await pumpEventQueue();
      camera.firstPicture.complete();
      await started;
      await disposed;
      expect(camera.calls, ['start', 'stop', 'dispose']);
      expect(camera.folder.listSync(), isEmpty);
    });

    test('gives the camera back when the recording never ends', () async {
      final camera = useFakeCamera()..stuck = true;
      final capture = CameraVideoCapture();
      await capture.start();
      await capture.dispose();
      expect(camera.calls, ['start', 'stop', 'dispose']);
      expect(camera.folder.listSync(), isEmpty);
    });
  });

  test('the connection to the own core starts at full quality', () {
    const sdp = 'v=0\r\n'
        'm=audio 9 UDP/TLS/RTP/SAVPF 111\r\n'
        'a=rtpmap:111 opus/48000/2\r\n'
        'a=fmtp:111 minptime=10\r\n'
        'm=video 9 UDP/TLS/RTP/SAVPF 96 97 98\r\n'
        'a=rtpmap:96 VP8/90000\r\n'
        'a=rtpmap:97 rtx/90000\r\n'
        'a=fmtp:97 apt=96\r\n'
        'a=rtpmap:98 VP9/90000\r\n'
        'a=fmtp:98 profile-id=0\r\n';
    final lines = CoreVideoCapture.withStartBitrate(sdp).split('\r\n');
    expect(lines, contains('a=fmtp:111 minptime=10'));
    expect(lines, contains('a=fmtp:96 x-google-start-bitrate=1500'));
    expect(lines, contains('a=fmtp:97 apt=96'));
    expect(
        lines, contains('a=fmtp:98 profile-id=0;x-google-start-bitrate=1500'));
    expect(lines.last, isEmpty);
  });
}

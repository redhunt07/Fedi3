/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:fedi3/services/voice/video_capture.dart';
import 'package:fedi3/services/voice/voice_player.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:record/record.dart';

/// A native player that only remembers what it was asked.
class FakeVoiceEngine implements VoiceEngine {
  final List<String> calls = [];
  int failures = 0;

  final _position = StreamController<Duration>.broadcast(sync: true);
  final _duration = StreamController<Duration>.broadcast(sync: true);
  final _playing = StreamController<bool>.broadcast(sync: true);
  final _completed = StreamController<void>.broadcast(sync: true);
  final _errors = StreamController<String>.broadcast(sync: true);

  void at(Duration position, Duration duration) {
    _duration.add(duration);
    _position.add(position);
  }

  void complete() {
    _playing.add(false);
    _completed.add(null);
  }

  @override
  Stream<Duration> get position => _position.stream;
  @override
  Stream<Duration> get duration => _duration.stream;
  @override
  Stream<bool> get playing => _playing.stream;
  @override
  Stream<void> get completed => _completed.stream;
  @override
  Stream<String> get errors => _errors.stream;

  @override
  Future<void> open(String url) async {
    calls.add('open $url');
    if (failures > 0) {
      failures--;
      throw StateError('no network');
    }
  }

  @override
  Future<void> play() async {
    calls.add('play');
    _playing.add(true);
  }

  @override
  Future<void> pause() async {
    calls.add('pause');
    _playing.add(false);
  }

  @override
  Future<void> seek(Duration to) async => calls.add('seek ${to.inSeconds}');
  @override
  Future<void> speed(double rate) async => calls.add('speed $rate');
  @override
  Future<void> dispose() async => calls.add('dispose');
}

/// Uses a fake player for the voice messages of this test.
FakeVoiceEngine useFakeVoicePlayer() {
  final engine = FakeVoiceEngine();
  final player = VoicePlayer(engine: () => engine);
  VoicePlayer.instance = player;
  addTearDown(player.stop);
  return engine;
}

/// A microphone that writes [content] in the file it is given.
class FakeRecorder extends Fake implements AudioRecorder {
  FakeRecorder({this.allowed = true, this.content = const [1, 2, 3]});

  final bool allowed;
  final List<int> content;
  final List<String> calls = [];
  final levels = StreamController<Amplitude>.broadcast(sync: true);
  String? path;

  void speak([int samples = 10]) {
    for (var i = 0; i < samples; i++) {
      levels.add(Amplitude(current: -45.0 + i * 4, max: 0));
    }
  }

  @override
  Future<bool> hasPermission({bool request = true}) async => allowed;

  @override
  Future<void> start(RecordConfig config, {required String path}) async {
    calls.add('start');
    this.path = path;
    File(path).writeAsBytesSync(content);
  }

  @override
  Stream<Amplitude> onAmplitudeChanged(Duration interval) => levels.stream;
  @override
  Future<void> pause() async => calls.add('pause');
  @override
  Future<void> resume() async => calls.add('resume');
  @override
  Future<String?> stop() async {
    calls.add('stop');
    return path;
  }

  @override
  Future<void> dispose() async => calls.add('dispose');
}

class FakeCapture implements VideoCapture {
  FakeCapture({this.problem, this.content = const [1, 2, 3]});

  final CaptureProblem? problem;
  final List<int>? content;
  final List<String> calls = [];

  @override
  String get extension => 'webm';

  @override
  Future<void> start() async {
    calls.add('start');
    if (problem != null) throw CaptureException(problem!);
  }

  @override
  Widget preview() => const SizedBox.expand(key: Key('camera'));
  @override
  bool get canFlip => true;
  @override
  Future<void> flip() async => calls.add('flip');

  @override
  Future<Uint8List?> stop() async {
    calls.add('stop');
    return content == null ? null : Uint8List.fromList(content!);
  }

  @override
  Future<void> dispose() async => calls.add('dispose');
}

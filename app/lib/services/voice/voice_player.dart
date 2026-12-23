/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:media_kit/media_kit.dart';

import '../video_player.dart';

/// What [VoicePlayer] needs from the native player.
abstract class VoiceEngine {
  Stream<Duration> get position;
  Stream<Duration> get duration;
  Stream<bool> get playing;
  Stream<void> get completed;
  Stream<String> get errors;

  Future<void> open(String url);
  Future<void> play();
  Future<void> pause();
  Future<void> seek(Duration to);
  Future<void> speed(double rate);
  Future<void> dispose();
}

/// libmpv, which plays the videos too: it reads every format that the clients
/// of the other platforms record.
class _MpvEngine implements VoiceEngine {
  final Player _player = createVideoPlayer();

  @override
  Stream<Duration> get position => _player.stream.position;
  @override
  Stream<Duration> get duration => _player.stream.duration;
  @override
  Stream<bool> get playing => _player.stream.playing;
  @override
  Stream<void> get completed => _player.stream.completed.where((done) => done);
  @override
  Stream<String> get errors => _player.stream.error;

  @override
  Future<void> open(String url) => _player.open(Media(url), play: false);
  @override
  Future<void> play() => _player.play();
  @override
  Future<void> pause() => _player.pause();
  @override
  Future<void> seek(Duration to) => _player.seek(to);
  @override
  Future<void> speed(double rate) => _player.setRate(rate);
  @override
  Future<void> dispose() => _player.dispose();
}

/// Plays the voice messages, one at a time.
///
/// Nothing is downloaded before the user asks for it: a chat with fifty voice
/// messages opened fifty players.
class VoicePlayer extends ChangeNotifier {
  VoicePlayer({VoiceEngine Function()? engine})
      : _create = engine ?? _MpvEngine.new;

  static VoicePlayer instance = VoicePlayer();

  static const speeds = [1.0, 1.5, 2.0];

  final VoiceEngine Function() _create;
  VoiceEngine? _engine;
  final List<StreamSubscription<Object?>> _subscriptions = [];
  Timer? _idle;

  /// The message that plays, or is paused.
  String? url;
  Duration position = Duration.zero;
  Duration duration = Duration.zero;
  bool playing = false;
  bool loading = false;

  /// The message that could not be played.
  String? failed;
  double speed = 1;

  /// Gives the message to play when [url] ends, if any.
  String? Function(String url)? next;

  bool isCurrent(String url) => this.url == url;

  Future<void> toggle(String url) async {
    if (!isCurrent(url) || failed == url) return _open(url);
    if (loading) return;
    if (playing) {
      await _engine?.pause();
    } else {
      await _engine?.play();
    }
  }

  Future<void> _open(String url) async {
    _idle?.cancel();
    this.url = url;
    position = Duration.zero;
    duration = Duration.zero;
    failed = null;
    loading = true;
    playing = false;
    notifyListeners();
    try {
      final engine = _engine ??= _listen(_create());
      await engine.open(url);
      if (!isCurrent(url)) return;
      await engine.speed(speed);
      await engine.play();
    } catch (error) {
      if (isCurrent(url)) _fail('$error');
    }
  }

  VoiceEngine _listen(VoiceEngine engine) {
    _subscriptions.addAll([
      engine.position.listen((value) {
        position = value;
        notifyListeners();
      }),
      engine.duration.listen((value) {
        if (value > Duration.zero) duration = value;
        notifyListeners();
      }),
      engine.playing.listen((value) {
        playing = value;
        if (value) loading = false;
        notifyListeners();
      }),
      engine.completed.listen((_) => _completed()),
      engine.errors.listen(_fail),
    ]);
    return engine;
  }

  void _fail(String error) {
    debugPrint('Voice message not played: $error');
    failed = url;
    loading = false;
    playing = false;
    notifyListeners();
  }

  void _completed() {
    final ended = url;
    if (ended == null || failed == ended) return;
    final following = next?.call(ended);
    if (following != null) {
      unawaited(_open(following));
      return;
    }
    url = null;
    playing = false;
    position = Duration.zero;
    notifyListeners();
    // The native player keeps the sound device open.
    _idle = Timer(const Duration(seconds: 20), stop);
  }

  /// Goes to a point of the message, from 0 to 1.
  Future<void> seek(double part) async {
    if (url == null || duration == Duration.zero) return;
    position = duration * part.clamp(0.0, 1.0);
    notifyListeners();
    await _engine?.seek(position);
  }

  Future<void> nextSpeed() async {
    speed = speeds[(speeds.indexOf(speed) + 1) % speeds.length];
    notifyListeners();
    await _engine?.speed(speed);
  }

  /// Ends the playback: a call starts, a message is recorded or the chat is
  /// closed.
  Future<void> stop() async {
    _idle?.cancel();
    url = null;
    playing = false;
    loading = false;
    position = Duration.zero;
    final engine = _engine;
    _engine = null;
    final subscriptions = [..._subscriptions];
    _subscriptions.clear();
    notifyListeners();
    for (final subscription in subscriptions) {
      unawaited(subscription.cancel());
    }
    await engine?.dispose();
  }
}

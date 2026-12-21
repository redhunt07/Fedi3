/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:path_provider/path_provider.dart';

import '../core/core_api.dart';
import '../model/live_replay.dart';
import 'busy_activity.dart';
import 'media_upload_service.dart';

/// One recorded piece of a live and what happened while it was recorded.
class LiveReplaySegment {
  LiveReplaySegment({required this.path, required this.startedAt});

  final String path;
  final DateTime startedAt;
  DateTime? endedAt;
  final List<LiveReplayEvent> events = [];

  Duration get length => (endedAt ?? DateTime.now()).difference(startedAt);
}

/// Records the broadcaster's own stream while a live is on, so it can be
/// shared to the story when it ends, with its comments and reactions.
///
/// The phone encoder writes about 6 Mbit/s, so the recording is cut into
/// short files: each fits the media upload limit and becomes one story
/// segment, played back to back like any multi-part story.
class LiveReplayRecorder {
  LiveReplayRecorder({
    required this.liveId,
    required this.title,
    required this.videoTrack,
  });

  /// Length of one story segment.
  static const segmentLength = Duration(seconds: 20);

  /// The replay keeps the first part of a longer live.
  static const maxSegments = 30;
  static Duration get maxLength => segmentLength * maxSegments;

  /// Largest file sent to the core (its limit is 32 MiB).
  static const maxSegmentBytes = 30 * 1024 * 1024;

  /// Recording to a file is available on the phone builds only, which are
  /// also the only ones that publish stories.
  static bool get supported => Platform.isAndroid || Platform.isIOS;

  final String liveId;
  final String title;
  final MediaStreamTrack videoTrack;

  final List<LiveReplaySegment> segments = [];
  final List<LiveReplayEvent> _pending = [];
  MediaRecorder? _recorder;
  LiveReplaySegment? _current;
  Timer? _rotate;
  Directory? _dir;
  bool _stopped = false;
  bool _rotating = false;
  int peakViewers = 0;

  /// The live went on past [maxLength].
  bool truncated = false;

  Duration get duration =>
      segments.fold(Duration.zero, (sum, s) => sum + s.length);

  Future<void> start() async {
    final base = await getTemporaryDirectory();
    final safe = liveId.replaceAll(RegExp(r'[^A-Za-z0-9_-]'), '_');
    final dir = Directory('${base.path}/live-replay/$safe');
    await dir.create(recursive: true);
    _dir = dir;
    await _startSegment();
    _rotate = Timer.periodic(segmentLength, (_) => unawaited(_next()));
  }

  Future<void> _startSegment() async {
    final dir = _dir;
    if (dir == null || _stopped) return;
    if (segments.length >= maxSegments) {
      truncated = true;
      _rotate?.cancel();
      return;
    }
    final segment = LiveReplaySegment(
      path: '${dir.path}/part-${segments.length + 1}.mp4',
      startedAt: DateTime.now(),
    );
    // Keep the photo gallery out of it: the file is for the story only.
    final recorder = MediaRecorder(albumName: null);
    try {
      await recorder.start(
        segment.path,
        videoTrack: videoTrack,
        audioChannel: RecorderAudioChannel.INPUT,
      );
    } catch (e) {
      debugPrint('live replay: recorder failed: $e');
      _stopped = true;
      _rotate?.cancel();
      return;
    }
    _recorder = recorder;
    _current = segment;
    segments.add(segment);
    // What happened while the files were switched opens the new segment.
    for (final e in _pending) {
      segment.events.add(LiveReplayEvent(
          offsetMs: 0, kind: e.kind, actor: e.actor, text: e.text));
    }
    _pending.clear();
  }

  Future<void> _closeSegment() async {
    final recorder = _recorder;
    final segment = _current;
    _recorder = null;
    _current = null;
    if (recorder == null || segment == null) return;
    segment.endedAt = DateTime.now();
    try {
      await recorder.stop();
    } catch (e) {
      debugPrint('live replay: stop failed: $e');
    }
  }

  Future<void> _next() async {
    if (_stopped || _rotating) return;
    _rotating = true;
    try {
      await _closeSegment();
      await _startSegment();
    } finally {
      _rotating = false;
    }
  }

  /// A comment, a reaction or a join, at the current point of the recording.
  void add(String kind, String actor, String text) {
    if (_stopped && _current == null) return;
    final segment = _current;
    if (segment == null) {
      if (!_stopped) {
        _pending.add(
            LiveReplayEvent(offsetMs: 0, kind: kind, actor: actor, text: text));
      }
      return;
    }
    if (segment.events.length >= LiveReplayInfo.maxEvents) return;
    segment.events.add(LiveReplayEvent(
      offsetMs: DateTime.now().difference(segment.startedAt).inMilliseconds,
      kind: kind,
      actor: actor,
      text: text,
    ));
  }

  Future<void> stop() async {
    if (_stopped && _current == null) return;
    _stopped = true;
    _rotate?.cancel();
    while (_rotating) {
      await Future<void>.delayed(const Duration(milliseconds: 50));
    }
    await _closeSegment();
  }

  /// Files that hold something, in order.
  Future<List<LiveReplaySegment>> usable() async {
    final out = <LiveReplaySegment>[];
    for (final s in segments) {
      final file = File(s.path);
      if (!await file.exists()) continue;
      final size = await file.length();
      if (size < 4096 || size > maxSegmentBytes) continue;
      // Shorter than a second: the gap of a switch, not worth a story.
      if (s.length < const Duration(seconds: 1)) continue;
      out.add(s);
    }
    return out;
  }

  Future<int> totalBytes() async {
    var total = 0;
    for (final s in await usable()) {
      total += await File(s.path).length();
    }
    return total;
  }

  Future<void> discard() async {
    await stop();
    final dir = _dir;
    if (dir == null) return;
    try {
      await dir.delete(recursive: true);
    } catch (_) {}
  }

  /// Uploads every segment and posts it as a story that carries its part of
  /// the chat. [onProgress] gets (done, total).
  Future<void> publish(
    CoreApi api, {
    void Function(int done, int total)? onProgress,
  }) async {
    await stop();
    final parts = await usable();
    if (parts.isEmpty) throw StateError('empty recording');
    BusyActivity.enter();
    try {
      onProgress?.call(0, parts.length);
      for (var i = 0; i < parts.length; i++) {
        final segment = parts[i];
        final file = File(segment.path);
        final upload = await MediaUploadService.upload(
          api,
          bytes: await file.readAsBytes(),
          filename: 'live-${i + 1}.mp4',
        );
        final mediaId = (upload['id'] as String?)?.trim() ?? '';
        if (mediaId.isEmpty) throw StateError('Missing media ID');
        final info = LiveReplayInfo(
          liveId: liveId,
          title: title,
          part: i + 1,
          parts: parts.length,
          events: segment.events,
          peakViewers: peakViewers,
        );
        await api.postNote(
          content: '',
          public: true,
          mediaIds: [mediaId],
          visualKind: 'story',
          extra: {'fedi3LiveReplay': info.toJson()},
        );
        try {
          await file.delete();
        } catch (_) {}
        onProgress?.call(i + 1, parts.length);
      }
      await discard();
    } finally {
      BusyActivity.leave();
    }
  }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import '../core/core_api.dart';
import '../model/live_replay.dart';
import 'busy_activity.dart';
import 'media_upload_service.dart';

/// The recording of a live the core kept when it ended: WebM parts of about
/// thirty seconds, each with the comments, reactions and joins of its time.
class LiveReplaySummary {
  const LiveReplaySummary({
    required this.liveId,
    required this.title,
    required this.peakViewers,
    required this.truncated,
    required this.parts,
  });

  final String liveId;
  final String title;
  final int peakViewers;
  final bool truncated;
  final List<LiveReplayPartInfo> parts;

  Duration get duration =>
      parts.fold(Duration.zero, (sum, p) => sum + p.duration);
  int get bytes => parts.fold(0, (sum, p) => sum + p.bytes);

  static LiveReplaySummary? tryParse(Map<String, dynamic>? json) {
    if (json == null) return null;
    final raw = json['parts'];
    final parts = <LiveReplayPartInfo>[];
    if (raw is List) {
      for (final item in raw.whereType<Map>()) {
        final index = item['index'];
        if (index is! num) continue;
        final events = <LiveReplayEvent>[];
        final list = item['events'];
        if (list is List) {
          for (final e in list) {
            final parsed = LiveReplayEvent.tryParse(e);
            if (parsed != null) events.add(parsed);
          }
        }
        parts.add(LiveReplayPartInfo(
          index: index.toInt(),
          duration: Duration(
              milliseconds: (item['duration_ms'] as num?)?.toInt() ?? 0),
          bytes: (item['bytes'] as num?)?.toInt() ?? 0,
          events: events,
        ));
      }
    }
    if (parts.isEmpty) return null;
    return LiveReplaySummary(
      liveId: json['live_id']?.toString() ?? '',
      title: json['title']?.toString() ?? '',
      peakViewers: (json['peak_viewers'] as num?)?.toInt() ?? 0,
      truncated: json['truncated'] == true,
      parts: parts,
    );
  }
}

class LiveReplayPartInfo {
  const LiveReplayPartInfo({
    required this.index,
    required this.duration,
    required this.bytes,
    required this.events,
  });

  final int index;
  final Duration duration;
  final int bytes;
  final List<LiveReplayEvent> events;
}

class LiveReplayService {
  LiveReplayService._();

  /// The longest replay the core keeps.
  static const maxLength = Duration(minutes: 30);

  static Future<LiveReplaySummary?> fetch(CoreApi api) async =>
      LiveReplaySummary.tryParse(await api.fetchLiveReplay());

  /// Publishes every part as a story segment that carries its events, then
  /// deletes the recording. [onProgress] gets (done, total).
  static Future<void> publish(
    CoreApi api,
    LiveReplaySummary replay, {
    void Function(int done, int total)? onProgress,
  }) async {
    final total = replay.parts.length;
    BusyActivity.enter();
    try {
      onProgress?.call(0, total);
      for (var i = 0; i < total; i++) {
        final part = replay.parts[i];
        final bytes = await api.fetchLiveReplayPart(part.index);
        final upload = await MediaUploadService.upload(api,
            bytes: bytes, filename: 'live-${i + 1}.webm', convert: false);
        final mediaId = (upload['id'] as String?)?.trim() ?? '';
        if (mediaId.isEmpty) throw StateError('Missing media ID');
        final info = LiveReplayInfo(
          liveId: replay.liveId,
          title: replay.title,
          part: i + 1,
          parts: total,
          events: part.events,
          peakViewers: replay.peakViewers,
        );
        await api.postNote(
          content: '',
          public: true,
          mediaIds: [mediaId],
          visualKind: 'story',
          extra: {'fedi3LiveReplay': info.toJson()},
        );
        onProgress?.call(i + 1, total);
      }
      await api.discardLiveReplay();
    } finally {
      BusyActivity.leave();
    }
  }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

/// One moment of a recorded live: a comment, a reaction or someone joining,
/// [offsetMs] after the start of the story segment that carries it.
class LiveReplayEvent {
  const LiveReplayEvent({
    required this.offsetMs,
    required this.kind,
    required this.actor,
    required this.text,
  });

  final int offsetMs;

  /// `chat`, `reaction` or `join`.
  final String kind;
  final String actor;
  final String text;

  Map<String, dynamic> toJson() => {
        't': offsetMs,
        'k': kind,
        if (actor.isNotEmpty) 'a': actor,
        if (text.isNotEmpty) 'x': text,
      };

  static LiveReplayEvent? tryParse(Object? raw) {
    if (raw is! Map) return null;
    final t = raw['t'];
    final kind = raw['k']?.toString() ?? '';
    if (t is! num || !const {'chat', 'reaction', 'join'}.contains(kind)) {
      return null;
    }
    return LiveReplayEvent(
      offsetMs: t.toInt().clamp(0, 1 << 31),
      kind: kind,
      actor: raw['a']?.toString() ?? '',
      // Remote content: keep it short, it is drawn over the video.
      text: _clip(raw['x']?.toString() ?? '', 280),
    );
  }
}

/// A live saved to the story: each story segment carries its part number and
/// the comments and reactions that happened while it was recorded, so the
/// replay shows them at the same moment as during the broadcast.
class LiveReplayInfo {
  const LiveReplayInfo({
    required this.liveId,
    required this.title,
    required this.part,
    required this.parts,
    required this.events,
    this.peakViewers = 0,
  });

  final String liveId;
  final String title;
  final int part;
  final int parts;
  final List<LiveReplayEvent> events;
  final int peakViewers;

  /// Kept below the object size limits of other servers.
  static const maxEvents = 300;

  Map<String, dynamic> toJson() => {
        'liveId': liveId,
        if (title.isNotEmpty) 'title': title,
        'part': part,
        'parts': parts,
        if (peakViewers > 0) 'viewers': peakViewers,
        'events': [
          for (final e in events.take(maxEvents)) e.toJson(),
        ],
      };

  static LiveReplayInfo? tryParse(Object? raw) {
    if (raw is! Map) return null;
    final liveId = raw['liveId']?.toString() ?? '';
    final part = raw['part'];
    final parts = raw['parts'];
    if (liveId.isEmpty || part is! num || parts is! num) return null;
    final events = <LiveReplayEvent>[];
    final list = raw['events'];
    if (list is List) {
      for (final item in list) {
        final e = LiveReplayEvent.tryParse(item);
        if (e != null) events.add(e);
        if (events.length >= maxEvents) break;
      }
    }
    events.sort((a, b) => a.offsetMs.compareTo(b.offsetMs));
    final viewers = raw['viewers'];
    return LiveReplayInfo(
      liveId: liveId,
      title: _clip(raw['title']?.toString() ?? '', 120),
      part: part.toInt().clamp(1, 999),
      parts: parts.toInt().clamp(1, 999),
      events: events,
      peakViewers: viewers is num ? viewers.toInt().clamp(0, 1 << 30) : 0,
    );
  }
}

String _clip(String value, int max) =>
    value.length <= max ? value : value.substring(0, max);

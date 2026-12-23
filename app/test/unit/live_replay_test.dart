/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/model/live_replay.dart';
import 'package:fedi3/model/note_models.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('a live replay survives the round trip through the story object', () {
    const info = LiveReplayInfo(
      liveId: 'urn:fedi3:live:abc',
      title: 'Sunday stream',
      part: 2,
      parts: 3,
      peakViewers: 12,
      events: [
        LiveReplayEvent(
            offsetMs: 4200, kind: 'chat', actor: 'https://a/u/x', text: 'hi'),
        LiveReplayEvent(offsetMs: 900, kind: 'reaction', actor: '', text: '🔥'),
      ],
    );
    final note = Note.tryParse({
      'type': 'Note',
      'id': 'https://example.test/objects/1',
      'fedi3MediaKind': 'story',
      'expiresAt': '2999-01-01T00:00:00Z',
      'fedi3LiveReplay': info.toJson(),
    })!;
    final replay = note.liveReplay!;
    expect(replay.liveId, info.liveId);
    expect(replay.title, 'Sunday stream');
    expect(replay.part, 2);
    expect(replay.parts, 3);
    expect(replay.peakViewers, 12);
    // Sorted by time, so the viewer can walk them as the video plays.
    expect(replay.events.map((e) => e.kind), ['reaction', 'chat']);
    expect(replay.events.last.text, 'hi');
  });

  test('remote replay data is validated and bounded', () {
    expect(LiveReplayInfo.tryParse(null), isNull);
    expect(LiveReplayInfo.tryParse({'liveId': 'x'}), isNull);
    final parsed = LiveReplayInfo.tryParse({
      'liveId': 'x',
      'part': 1,
      'parts': 1,
      'title': 'T' * 500,
      'events': [
        {'t': 10, 'k': 'script', 'x': 'nope'},
        {'t': 'bad', 'k': 'chat'},
        {'t': 20, 'k': 'chat', 'x': 'y' * 1000},
        for (var i = 0; i < 1000; i++) {'t': i, 'k': 'reaction', 'x': '❤️'},
      ],
    })!;
    expect(parsed.title.length, 120);
    expect(parsed.events.length, LiveReplayInfo.maxEvents);
    expect(parsed.events.every((e) => e.kind != 'script'), isTrue);
    final chat = parsed.events.where((e) => e.kind == 'chat');
    expect(chat.single.text.length, 280);
  });

  test('a plain story has no replay', () {
    final note = Note.tryParse({
      'type': 'Note',
      'id': 'https://example.test/objects/2',
      'fedi3MediaKind': 'story',
    })!;
    expect(note.liveReplay, isNull);
  });
}

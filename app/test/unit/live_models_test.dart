/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/core/core_api.dart';
import 'package:fedi3/ui/screens/story_viewer_screen.dart';
import 'package:flutter_test/flutter_test.dart';

Map<String, dynamic> live(String actor, String liveId) => {
      'type': 'Create',
      'actor': actor,
      'object': {
        'type': 'Note',
        'attributedTo': '$actor/',
        'fedi3MediaKind': 'live',
        'fedi3LiveId': liveId,
      },
    };

void main() {
  const me = 'https://me.example/users/me';
  const alice = 'https://a.example/users/alice';
  const bob = 'https://b.example/users/bob';

  test('live tray keeps the newest live per broadcaster, mine first', () {
    final lives = LiveAnnouncement.fromActivities([
      live(alice, 'urn:fedi3:live:new'),
      live(alice, 'urn:fedi3:live:old'),
      live(me, 'urn:fedi3:live:mine'),
      live(bob, ''),
      live(bob, 'urn:fedi3:live:bob'),
    ], me);
    expect(lives.map((l) => '${l.actor} ${l.liveId} ${l.own}'), [
      '$me urn:fedi3:live:mine true',
      '$alice urn:fedi3:live:new false',
      '$bob urn:fedi3:live:bob false',
    ]);
  });

  test('a live of this account can be watched unless it runs here', () {
    LiveAnnouncement tray(bool here) {
      final activity = live('https://me.anchor.example', 'urn:fedi3:live:mine');
      activity['object'] = {
        ...activity['object'] as Map,
        'fedi3LiveHere': here,
      };
      return LiveAnnouncement.fromActivities([activity], me).single;
    }

    // The announcement names the identity anchor, not the relay actor.
    expect(tray(false).own, isTrue);
    expect(tray(false).here, isFalse);
    expect(tray(true).here, isTrue);
  });

  test('live poll parses the viewer state', () {
    final poll = LivePoll.fromJson({
      'active': false,
      'role': 'viewer',
      'live_id': 'urn:fedi3:live:x',
      'viewers': 3,
      'ended': 'full',
      'offer': 'v=0',
      'cursor': 7,
      'events': [
        {'id': 'e1', 'kind': 'chat', 'actor': alice, 'text': 'ciao'},
        'garbage',
      ],
      'candidates': [
        {'candidate': 'candidate:1', 'sdpMid': '0', 'sdpMLineIndex': 0},
      ],
    });
    expect(poll.role, 'viewer');
    expect(poll.viewers, 3);
    expect(poll.ended, 'full');
    expect(poll.cursor, 7);
    expect(poll.events.single.text, 'ciao');
    expect(poll.candidates.single['sdpMLineIndex'], 0);
    expect(LivePoll.fromJson(const {}).active, isFalse);
  });
}

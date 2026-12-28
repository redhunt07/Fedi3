/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/state/story_seen_store.dart';
import 'package:fedi3/ui/screens/story_viewer_screen.dart';
import 'package:flutter_test/flutter_test.dart';

Map<String, dynamic> story(String id, String actor, DateTime published,
        {DateTime? expires, String kind = 'story'}) =>
    {
      'id': '$id/activity',
      'type': 'Create',
      'actor': actor,
      'object': {
        'id': id,
        'type': 'Note',
        'attributedTo': actor,
        'content': '',
        'published': published.toUtc().toIso8601String(),
        'fedi3MediaKind': kind,
        'expiresAt': (expires ?? DateTime.now().add(const Duration(hours: 1)))
            .toUtc()
            .toIso8601String(),
        'attachment': [
          {'type': 'Document', 'url': '$id.jpg', 'mediaType': 'image/jpeg'}
        ],
      },
    };

void main() {
  test('stories group by author, oldest first, unseen authors first', () {
    final now = DateTime.now();
    const alice = 'https://a.test/users/alice';
    const bob = 'https://b.test/users/bob';
    final groups = StoryGroup.fromActivities([
      story(
          'https://a.test/s/2', alice, now.subtract(const Duration(hours: 1))),
      story(
          'https://a.test/s/1', alice, now.subtract(const Duration(hours: 3))),
      story(
          'https://b.test/s/1', bob, now.subtract(const Duration(minutes: 5))),
      story(
          'https://b.test/s/old', bob, now.subtract(const Duration(hours: 30)),
          expires: now.subtract(const Duration(hours: 6))),
      story('https://b.test/r/1', bob, now, kind: 'reel'),
    ]);
    expect(groups.map((g) => g.actor), [bob, alice]);
    expect(groups.first.items, hasLength(1));
    expect(groups.last.noteAt(0).id, 'https://a.test/s/1');
    expect(groups.last.firstUnseen, 0);

    StorySeenStore.add('https://b.test/s/1');
    StorySeenStore.add('https://a.test/s/1');
    expect(groups.last.firstUnseen, 1);
    final resorted = StoryGroup.fromActivities([
      story(
          'https://a.test/s/1', alice, now.subtract(const Duration(hours: 3))),
      story(
          'https://a.test/s/2', alice, now.subtract(const Duration(hours: 1))),
      story(
          'https://b.test/s/1', bob, now.subtract(const Duration(minutes: 5))),
    ]);
    // Bob's only story was watched, so Alice's unwatched one comes first.
    expect(resorted.map((g) => g.actor), [alice, bob]);
  });
}

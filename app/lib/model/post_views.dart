/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

/// Someone who watched a story of this account.
class PostViewer {
  const PostViewer({required this.actor, this.liked = false});

  final String actor;
  final bool liked;
}

/// How many people watched a story or a reel. [viewers] is filled only for the
/// stories of this account.
class PostViews {
  const PostViews({this.count = 0, this.viewers = const []});

  final int count;
  final List<PostViewer> viewers;

  /// Null when the answer does not hold a number of views.
  static PostViews? tryParse(Map<String, dynamic> json) {
    final count = json['count'];
    if (count is! int) return null;
    final viewers = json['viewers'];
    return PostViews(count: count, viewers: [
      if (viewers is List)
        for (final viewer in viewers.whereType<Map>())
          if (viewer['actor'] case final String actor when actor.isNotEmpty)
            PostViewer(actor: actor, liked: viewer['liked'] == true),
    ]);
  }
}

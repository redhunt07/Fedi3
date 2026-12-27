/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'interaction.dart';
import 'poll.dart';

/// A post kept on this device to be published at [publishAt].
class ScheduledPost {
  const ScheduledPost({
    required this.id,
    required this.publishAt,
    required this.activity,
    this.failed = false,
    this.error,
  });

  final String id;
  final DateTime publishAt;

  /// The activity as the outbox will receive it.
  final Map<String, dynamic> activity;

  /// The core gave up: the post waits to be changed or deleted.
  final bool failed;
  final String? error;

  Map<String, dynamic> get object {
    final object = activity['object'];
    return object is Map ? object.cast<String, dynamic>() : const {};
  }

  String get contentHtml => object['content']?.toString() ?? '';
  String get summary => object['summary']?.toString() ?? '';
  bool get sensitive => object['sensitive'] == true;
  List<dynamic> get attachments {
    final raw = object['attachment'];
    return raw is List ? raw : const [];
  }

  PollDraft? get poll =>
      object['type'] == 'Question' ? PollDraft.fromJson(object) : null;

  /// The post that this one quotes, when it quotes one.
  String? get quoteUrl {
    final url = object['quoteUrl'];
    return url is String && url.isNotEmpty ? url : null;
  }

  /// Who can reply to the post, and who can quote it.
  InteractionAudience get replyAudience => _audience('canReply');
  InteractionAudience get quoteAudience => _audience('canQuote');

  InteractionAudience _audience(String key) {
    final policy = object['interactionPolicy'];
    final rule = policy is Map ? policy[key] : null;
    final allowed = rule is Map ? rule['automaticApproval'] : null;
    if (allowed is! List || allowed.isEmpty) {
      return InteractionAudience.everyone;
    }
    return allowed.first.toString().endsWith('/followers')
        ? InteractionAudience.followers
        : InteractionAudience.limited;
  }

  List<String> _addresses(String key) {
    final raw = activity[key];
    return raw is List ? raw.whereType<String>().toList() : const [];
  }

  /// The audience, as the composer names it.
  String get visibility {
    const public = 'https://www.w3.org/ns/activitystreams#Public';
    final to = _addresses('to');
    if (to.contains(public)) return 'public';
    return to.any((id) => id.endsWith('/followers')) ? 'followers' : 'direct';
  }

  /// Who a direct post is for.
  String get directTo =>
      visibility == 'direct' ? _addresses('to').firstOrNull ?? '' : '';

  static ScheduledPost? tryParse(Map<String, dynamic> json) {
    final id = json['id'];
    final at = DateTime.tryParse(json['publish_at']?.toString() ?? '');
    final activity = json['activity'];
    if (id is! String || at == null || activity is! Map) return null;
    return ScheduledPost(
      id: id,
      publishAt: at.toLocal(),
      activity: activity.cast<String, dynamic>(),
      failed: json['failed'] == true,
      error: json['error'] as String?,
    );
  }
}

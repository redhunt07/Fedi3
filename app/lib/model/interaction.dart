/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

/// Whom the author of a post lets reply to it, or quote it.
enum InteractionAudience {
  everyone,
  followers,

  /// Only who is mentioned for a reply, nobody for a quote. The author always can.
  limited;

  /// Reads the name the core and the preferences use; anything else is everyone.
  static InteractionAudience parse(Object? name) => values.firstWhere(
        (value) => value.name == name,
        orElse: () => everyone,
      );
}

/// What this account may do with a post, and what its author chose. The core
/// works it out (`fedi3Interaction`) and says nothing for a post open to all.
class PostInteraction {
  const PostInteraction({
    this.canReply = true,
    this.canQuote = true,
    this.replyAudience = InteractionAudience.everyone,
    this.quoteAudience = InteractionAudience.everyone,
  });

  static const open = PostInteraction();

  final bool canReply;
  final bool canQuote;
  final InteractionAudience replyAudience;
  final InteractionAudience quoteAudience;

  static PostInteraction parse(Object? json) {
    if (json is! Map) return open;
    return PostInteraction(
      canReply: json['reply'] != false,
      canQuote: json['quote'] != false,
      replyAudience: InteractionAudience.parse(json['replyAudience']),
      quoteAudience: InteractionAudience.parse(json['quoteAudience']),
    );
  }
}

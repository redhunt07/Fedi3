/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'chat_models.dart';

/// Who reads a private post.
sealed class PrivateAudience {
  const PrivateAudience();

  /// Value the composer keeps for the audience, also in a draft.
  String get key;

  /// The audience named by [key], or null for a public one.
  static PrivateAudience? parse(String key, {String title = ''}) {
    if (key == FriendsAudience.keyName) return const FriendsAudience();
    if (key.startsWith(CommunityAudience.prefix)) {
      return CommunityAudience(threadId: key, title: title);
    }
    return null;
  }

  static bool isPrivate(String key) => parse(key) != null;
}

/// The friends of this account: a list only its owner knows.
class FriendsAudience extends PrivateAudience {
  const FriendsAudience();

  static const keyName = 'friends';

  @override
  String get key => keyName;
}

/// The members of a private community.
class CommunityAudience extends PrivateAudience {
  const CommunityAudience({required this.threadId, required this.title});

  static const prefix = 'urn:fedi3:community:';

  final String threadId;
  final String title;

  @override
  String get key => threadId;
}

class PrivateReaction {
  const PrivateReaction({
    required this.reaction,
    required this.count,
    required this.mine,
  });

  final String reaction;
  final int count;
  final bool mine;
}

/// A post for friends or for a community, or an answer to one. It exists only
/// on the devices of its readers, encrypted on the way.
class PrivatePost {
  const PrivatePost({
    required this.id,
    required this.threadId,
    required this.friends,
    required this.threadTitle,
    required this.author,
    required this.mine,
    required this.createdAt,
    required this.html,
    required this.summary,
    required this.attachments,
    required this.replyTo,
    required this.to,
    required this.replies,
    required this.reactions,
  });

  final String id;
  final String threadId;

  /// For friends; otherwise for the community [threadTitle].
  final bool friends;
  final String threadTitle;
  final String author;
  final bool mine;
  final DateTime createdAt;
  final String html;

  /// Content warning: shown in place of the post until the reader opens it.
  final String summary;
  final List<ChatAttachment> attachments;
  final String? replyTo;

  /// The friend an answer of the author is for.
  final String? to;
  final int replies;
  final List<PrivateReaction> reactions;

  static PrivatePost? tryParse(Object? raw) {
    if (raw is! Map) return null;
    final id = raw['id']?.toString() ?? '';
    final author = raw['author']?.toString() ?? '';
    if (id.isEmpty || author.isEmpty) return null;
    String? text(String key) {
      final value = raw[key]?.toString().trim() ?? '';
      return value.isEmpty ? null : value;
    }

    final created = raw['created_at_ms'];
    return PrivatePost(
      id: id,
      threadId: raw['thread_id']?.toString() ?? '',
      friends: raw['audience'] == 'friends',
      threadTitle: text('thread_title') ?? '',
      author: author,
      mine: raw['mine'] == true,
      createdAt: DateTime.fromMillisecondsSinceEpoch(
          created is num ? created.toInt() : 0),
      html: raw['text']?.toString() ?? '',
      summary: text('summary') ?? '',
      attachments: [
        if (raw['attachments'] case final List list)
          for (final item in list.whereType<Map>())
            ChatAttachment.fromJson(item.cast<String, dynamic>()),
      ],
      replyTo: text('reply_to'),
      to: text('to'),
      replies: raw['replies'] is num ? (raw['replies'] as num).toInt() : 0,
      reactions: [
        if (raw['reactions'] case final List list)
          for (final item in list.whereType<Map>())
            if ((item['count'] is num ? (item['count'] as num).toInt() : 0) > 0)
              PrivateReaction(
                reaction: item['reaction']?.toString() ?? '',
                count: (item['count'] as num).toInt(),
                mine: item['me'] == true,
              ),
      ],
    );
  }

  static List<PrivatePost> parseList(Object? raw) => [
        if (raw is List)
          for (final item in raw)
            if (tryParse(item) case final post?) post,
      ];
}

/// A private community of this account.
class Community {
  const Community({
    required this.threadId,
    required this.title,
    required this.members,
    required this.owner,
  });

  final String threadId;
  final String title;
  final int members;

  /// Whether this account created it, and so may delete it.
  final bool owner;

  CommunityAudience get audience =>
      CommunityAudience(threadId: threadId, title: title);

  static List<Community> parseList(Object? raw) => [
        if (raw is List)
          for (final item in raw.whereType<Map>())
            Community(
              threadId: item['thread_id']?.toString() ?? '',
              title: item['title']?.toString() ?? '',
              members:
                  item['members'] is num ? (item['members'] as num).toInt() : 0,
              owner: item['role'] == 'owner',
            ),
      ];
}

/// The friends of this account, and the accounts that count it as a friend.
class FriendsList {
  const FriendsList({
    required this.friends,
    required this.friendOf,
    this.unreachable = const [],
  });

  final List<String> friends;
  final List<String> friendOf;

  /// Accounts that were not added: they cannot read encrypted posts.
  final List<String> unreachable;

  factory FriendsList.fromJson(Map<String, dynamic> json) {
    List<String> strings(Object? raw) =>
        [if (raw is List) ...raw.map((e) => e.toString())];
    return FriendsList(
      friends: strings(json['friends']),
      friendOf: [
        if (json['friend_of'] case final List list)
          for (final item in list.whereType<Map>())
            item['actor']?.toString() ?? '',
      ],
      unreachable: strings(json['unreachable']),
    );
  }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart';

/// Limits of a new poll, the same the core enforces.
const pollMinOptions = 2;
const pollMaxOptions = 6;
const pollMaxOptionChars = 50;

class PollOption {
  const PollOption({required this.name, required this.votes});

  final String name;
  final int votes;
}

/// A poll, as Mastodon writes it: a `Question` whose options are the notes of
/// `oneOf` (one answer) or `anyOf` (several).
@immutable
class Poll {
  const Poll({
    required this.options,
    required this.multiple,
    this.endsAt,
    this.closed = false,
    this.voters,
    this.ownVotes = const [],
  });

  final List<PollOption> options;
  final bool multiple;
  final DateTime? endsAt;
  final bool closed;

  /// People who voted, when the server of the poll says it.
  final int? voters;

  /// What this account voted (`fedi3PollVotes`, added by the core).
  final List<String> ownVotes;

  bool get voted => ownVotes.isNotEmpty;

  bool get ended =>
      closed || (endsAt != null && !endsAt!.isAfter(DateTime.now()));

  int get totalVotes => options.fold(0, (sum, option) => sum + option.votes);

  /// What a share is a share of: the people for a poll with several answers,
  /// the votes otherwise.
  int get base {
    final people = voters;
    return multiple && people != null && people > 0 ? people : totalVotes;
  }

  /// People who voted, or votes when their server does not count people.
  int get participants => voters ?? totalVotes;

  double share(PollOption option) {
    final of = base;
    return of <= 0 ? 0 : (option.votes / of).clamp(0, 1).toDouble();
  }

  static Poll? tryParse(Map<String, dynamic> json) {
    if (json['type'] != 'Question') return null;
    final one = json['oneOf'], any = json['anyOf'];
    final multiple = any is List &&
        any.isNotEmpty &&
        (one is! List || any.length > one.length);
    final raw = multiple ? any : one;
    if (raw is! List) return null;
    final options = <PollOption>[];
    for (final it in raw) {
      if (it is! Map) continue;
      final name = it['name'];
      if (name is! String || name.trim().isEmpty) continue;
      final replies = it['replies'];
      final votes = replies is Map ? replies['totalItems'] : null;
      options.add(PollOption(
          name: name.trim(), votes: votes is num ? votes.toInt() : 0));
    }
    if (options.isEmpty) return null;
    final closed = json['closed'];
    final voters = json['votersCount'];
    final own = json['fedi3PollVotes'];
    return Poll(
      options: options,
      multiple: multiple,
      endsAt: DateTime.tryParse(json['endTime']?.toString() ?? ''),
      closed: closed != null && closed != false,
      voters: voters is num ? voters.toInt() : null,
      ownVotes: own is List ? own.whereType<String>().toList() : const [],
    );
  }
}

/// Polls voted or read again here since the app started. The same post is on
/// several pages, each with the copy it downloaded: they all show the vote.
class PollUpdates {
  PollUpdates._();

  static final Map<String, Poll> _latest = {};
  static final ValueNotifier<int> _changes = ValueNotifier(0);
  static Listenable get changes => _changes;

  @visibleForTesting
  static void reset() => _latest.clear();

  static void set(String noteId, Poll poll) {
    _latest[noteId] = poll;
    _changes.value++;
  }

  /// The copy of a page wins once it knows the vote too.
  static Poll latest(String noteId, Poll poll) {
    final known = _latest[noteId];
    if (known == null || (poll.voted && !known.voted)) return poll;
    return poll.totalVotes > known.totalVotes && poll.voted == known.voted
        ? poll
        : known;
  }
}

/// A poll being written.
class PollDraft {
  PollDraft({
    required this.options,
    this.multiple = false,
    this.duration = const Duration(days: 1),
  });

  final List<String> options;
  final bool multiple;
  final Duration duration;

  static const durations = [
    Duration(minutes: 5),
    Duration(minutes: 30),
    Duration(hours: 1),
    Duration(hours: 6),
    Duration(days: 1),
    Duration(days: 3),
    Duration(days: 7),
  ];

  /// The options as they will be sent.
  List<String> get cleaned => [
        for (final option in options)
          if (option.trim().isNotEmpty) option.trim()
      ];

  bool get valid {
    final names = cleaned;
    return names.length >= pollMinOptions &&
        names.length <= pollMaxOptions &&
        names.toSet().length == names.length &&
        names.every((name) => name.runes.length <= pollMaxOptionChars);
  }

  /// The properties of a `Question`, to add to the post.
  Map<String, dynamic> toJson() => {
        multiple ? 'anyOf' : 'oneOf': cleaned,
        'fedi3PollExpiresIn': duration.inSeconds,
      };

  static PollDraft? fromJson(Map<String, dynamic> json) {
    final any = json['anyOf'], one = json['oneOf'];
    final raw = any is List ? any : one;
    if (raw is! List) return null;
    final seconds = json['fedi3PollExpiresIn'];
    return PollDraft(
      options: [
        for (final it in raw)
          if (it is String)
            it
          else if (it is Map && it['name'] is String)
            it['name'] as String,
      ],
      multiple: any is List,
      duration: Duration(seconds: seconds is num ? seconds.toInt() : 86400),
    );
  }
}

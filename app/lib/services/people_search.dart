/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import '../core/core_api.dart';
import '../model/core_config.dart';
import 'actor_repository.dart';

/// What a search of people has found until now.
class PeopleFound {
  const PeopleFound(this.people, {this.next, this.complete = false});

  final List<ActorProfile> people;

  /// Cursor of the next page.
  final String? next;

  /// Nobody else will be added to this page.
  final bool complete;
}

/// Finds people by a piece of their name or of their address: `mar`, `@mar`,
/// `mario@ser`. The device answers first with who this account knows, then its
/// relay with the rest of the Fedi3 network.
class PeopleSearch {
  PeopleSearch(CoreConfig config) : _api = CoreApi(config: config);

  final CoreApi _api;

  /// Profiles read from their servers to complete one page.
  static const _maxFetched = 12;

  static const _relations = ['following', 'chat', 'follower'];

  /// Gives the people found so far every time there is something new.
  ///
  /// [source] is the one of the core: `local`, `relay` or `all`. With [resolve]
  /// a whole address is asked to its server, which also finds who was never met.
  /// Throws only when nothing at all could be read.
  Stream<PeopleFound> find(
    String typed, {
    int limit = 30,
    String source = 'all',
    bool resolve = false,
  }) async* {
    final query = typed.trim();
    if (query.replaceAll('@', '').isEmpty) {
      yield const PeopleFound([], complete: true);
      return;
    }
    final found = <String, ActorProfile>{};
    final ranks = <String, int>{};
    String? next;
    Object? error;

    void add(ActorProfile profile, [Object? relation]) {
      final id = _key(profile.id);
      final known = found[id];
      if (known == null || (_isBare(known) && !_isBare(profile))) {
        found[id] = profile;
      }
      final rank = _relations.indexOf('$relation');
      if (rank >= 0) ranks[id] = rank;
    }

    Future<void> ask(String source) async {
      try {
        // Interactive search must also show available results while the relay is
        // still indexing. Strict full coverage is an API opt-in.
        final resp = await _api.searchUsers(
            query: query, source: source, consistency: 'best', limit: limit);
        final items = resp['items'];
        if (items is List) {
          for (final item in items.whereType<Map>()) {
            final profile = ActorProfile.tryParse(item.cast<String, dynamic>());
            if (profile != null) add(profile, item['fedi3Relation']);
          }
        }
        final cursor = resp['next'];
        next = cursor is String && cursor.trim().isNotEmpty ? cursor : null;
      } catch (e) {
        error = e;
      }
    }

    List<ActorProfile> sorted() {
      final order = <String, (int, int, int)>{};
      for (final (at, entry) in found.entries.indexed) {
        order[entry.key] = (
          entry.value.beginsWith(query) ? 0 : 1,
          ranks[entry.key] ?? _relations.length,
          at,
        );
      }
      final ids = found.keys.toList()
        ..sort((a, b) {
          final (a1, a2, a3) = order[a]!;
          final (b1, b2, b3) = order[b]!;
          if (a1 != b1) return a1.compareTo(b1);
          if (a2 != b2) return a2.compareTo(b2);
          return a3.compareTo(b3);
        });
      return [for (final id in ids) found[id]!];
    }

    /// Completes who is known only by address. The last part of an address is
    /// not always the name: who turns out to have another one is left out.
    Future<void> complete() async {
      final bare = sorted().where(_isBare).take(_maxFetched).toList();
      await Future.wait(bare.map((person) async {
        final profile = await ActorRepository.instance.getActor(person.id);
        if (profile == null) return;
        if (profile.matches(query)) {
          found[_key(person.id)] = profile;
        } else {
          found.remove(_key(person.id));
        }
      }));
    }

    if (source != 'relay') {
      await ask('local');
      ActorRepository.instance.searchCached(query).forEach(add);
      if (found.isNotEmpty) yield PeopleFound(sorted());
    }
    await Future.wait([
      if (source != 'local') ask(source),
      if (resolve && _isWholeAddress(query))
        () async {
          try {
            final profile = await ActorRepository.instance
                .getActor(await _api.resolveActorInput(query));
            if (profile != null) add(profile);
          } catch (_) {
            // Nobody has this address.
          }
        }(),
    ]);
    if (found.isEmpty && error != null) throw error!;
    if (found.values.any(_isBare)) {
      yield PeopleFound(sorted());
      await complete();
    }
    yield PeopleFound(sorted(), next: next, complete: true);
  }

  static String _key(String id) => id.replaceFirst(RegExp(r'/+$'), '');

  /// Only the address is known, not the profile.
  static bool _isBare(ActorProfile p) =>
      p.inbox.isEmpty || (p.name.isEmpty && p.iconUrl.isEmpty);

  static bool _isWholeAddress(String query) =>
      query.startsWith('http://') ||
      query.startsWith('https://') ||
      RegExp(r'^@?[^@\s]+@[^@\s]+\.[^@\s.]{2,}$').hasMatch(query);
}

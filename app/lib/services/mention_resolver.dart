/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import '../core/core_api.dart';
import 'actor_repository.dart';
import 'public_web_address.dart';

/// Finds the account behind a `@name@server` written in a chat.
class MentionResolver {
  MentionResolver._();

  static final MentionResolver instance = MentionResolver._();

  static const _retryAfter = Duration(minutes: 5);
  static const _maxEntries = 512;

  final Map<String, String> _found = {};
  final Map<String, DateTime> _failedAt = {};
  final Map<String, Future<String?>> _inflight = {};

  /// The answer that needs no network: this relay, or an account already seen.
  String? peek(String username, String host) {
    final handle = '$username@$host'.toLowerCase();
    final found = _found[handle];
    if (found != null) return found;
    final base = ActorRepository.instance.core?.call()?.publicBaseUrl.trim();
    if (base != null && Uri.tryParse(base)?.host.toLowerCase() == host) {
      return '${base.replaceAll(RegExp(r'/+$'), '')}/users/$username';
    }
    for (final p in ActorRepository.instance.searchCached(handle)) {
      if (p.handle.toLowerCase() == handle) return p.id;
    }
    return null;
  }

  /// Asks the server of the account. Null when it does not know it.
  Future<String?> resolve(String username, String host) async {
    final known = peek(username, host);
    if (known != null) return known;
    final handle = '$username@$host'.toLowerCase();
    final failed = _failedAt[handle];
    if (failed != null && DateTime.now().difference(failed) < _retryAfter) {
      return null;
    }
    return _inflight[handle] ??= _ask(handle, host).whenComplete(() {
      _inflight.remove(handle);
    });
  }

  Future<String?> _ask(String handle, String host) async {
    final config = ActorRepository.instance.core?.call();
    if (config == null ||
        !isPublicWebAddress(Uri(scheme: 'https', host: host))) {
      return null;
    }
    try {
      final id = await CoreApi(config: config).resolveActorInput(handle);
      if (_found.length >= _maxEntries) _found.remove(_found.keys.first);
      _failedAt.remove(handle);
      return _found[handle] = id;
    } catch (_) {
      // No such account, or its server is not reachable now.
      if (_failedAt.length >= _maxEntries) _failedAt.clear();
      _failedAt[handle] = DateTime.now();
      return null;
    }
  }
}

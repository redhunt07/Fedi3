/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:flutter/services.dart';

import '../core/core_http.dart';
import '../model/core_config.dart';

/// A short list of accounts to follow on a topic.
class StarterPack {
  const StarterPack({
    required this.id,
    required this.titles,
    required this.descriptions,
    required this.accounts,
  });

  final String id;
  final Map<String, String> titles;
  final Map<String, String> descriptions;

  /// `user@host` handles.
  final List<String> accounts;

  String title(String language) => titles[language] ?? titles['en'] ?? id;
  String description(String language) =>
      descriptions[language] ?? descriptions['en'] ?? '';
}

/// Loads the packs kept in the repository (`starter-packs/starter_packs.json`),
/// with the copy bundled in the app when the network copy is unavailable.
class StarterPackService {
  StarterPackService._();

  static const String schema = 'fedi3-starter-packs/v1';
  static const String sourceUrl =
      'https://raw.githubusercontent.com/redhunt07/Fedi3/main/starter-packs/starter_packs.json';
  static final RegExp _handle =
      RegExp(r'^[A-Za-z0-9_.-]{1,64}@[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+$');

  static Future<List<StarterPack>> load() async {
    try {
      final response = await CoreHttp.client
          .get(Uri.parse(sourceUrl))
          .timeout(const Duration(seconds: 5));
      if (response.statusCode == 200 && response.bodyBytes.length <= 262144) {
        final packs = parse(utf8.decode(response.bodyBytes));
        if (packs.isNotEmpty) return packs;
      }
    } catch (_) {
      // Offline or blocked: the bundled copy below is good enough.
    }
    return parse(
        await rootBundle.loadString('assets/starter_packs.json', cache: false));
  }

  static List<StarterPack> parse(String raw) {
    final json = jsonDecode(raw);
    if (json is! Map || json['schema'] != schema || json['packs'] is! List) {
      throw const FormatException('unsupported starter packs document');
    }
    final packs = <StarterPack>[];
    for (final item in (json['packs'] as List).whereType<Map>()) {
      final id = item['id'];
      final titles = _texts(item['title']);
      final accounts = item['accounts'] is List
          ? (item['accounts'] as List)
              .whereType<String>()
              .where(_handle.hasMatch)
              .toList()
          : const <String>[];
      if (id is! String || titles.isEmpty || accounts.isEmpty) continue;
      packs.add(StarterPack(
        id: id,
        titles: titles,
        descriptions: _texts(item['description']),
        accounts: accounts,
      ));
    }
    return packs;
  }

  static Map<String, String> _texts(Object? raw) => raw is Map
      ? {
          for (final e in raw.entries)
            if (e.key is String && e.value is String)
              e.key as String: e.value as String,
        }
      : const {};

  /// Accounts seen on the user's own relay, as `user@host`. Best effort.
  static Future<List<String>> relayPeople(CoreConfig config,
      {int limit = 12}) async {
    final base = Uri.tryParse(config.publicBaseUrl);
    if (base == null || base.host.isEmpty) return const [];
    try {
      final response = await CoreHttp.client
          .get(base.replace(path: '/_fedi3/relay/peers'))
          .timeout(const Duration(seconds: 5));
      final json = jsonDecode(response.body);
      if (response.statusCode != 200 || json is! Map) return const [];
      final people = <String>{};
      for (final item
          in (json['items'] as List? ?? const []).whereType<Map>()) {
        final actor = Uri.tryParse(item['actor_url']?.toString() ?? '');
        final user = item['username']?.toString() ?? '';
        if (actor == null || actor.host.isEmpty) continue;
        if (actor.host == base.host && user == config.username) continue;
        final handle = '$user@${actor.host}';
        if (_handle.hasMatch(handle)) people.add(handle);
      }
      return people.take(limit).toList();
    } catch (_) {
      return const [];
    }
  }
}

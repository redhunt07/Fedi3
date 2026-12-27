/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:collection';
import 'dart:convert';
import 'dart:io';

import 'package:http/http.dart' as http;
import 'package:path_provider/path_provider.dart';

import '../core/core_http.dart';

/// What a server says about itself through NodeInfo.
class InstanceInfo {
  const InstanceInfo({
    required this.host,
    required this.software,
    this.version = '',
    this.name = '',
  });

  final String host;

  /// Lowercase NodeInfo software name, for example `mastodon`.
  final String software;
  final String version;

  /// Name chosen by the administrators; empty when the server gives none.
  final String name;

  static final RegExp _softwareName = RegExp(r'^[a-z0-9][a-z0-9._-]{0,39}$');
  // Control characters and bidirectional overrides could disguise the text
  // around the badge.
  static final RegExp _unsafe = RegExp(
      '[\u0000-\u001f\u007f-\u009f\u200e\u200f\u202a-\u202e\u2066-\u2069]');

  static String _clean(Object? value, int max) {
    if (value is! String) return '';
    final text =
        value.replaceAll(_unsafe, ' ').replaceAll(RegExp(r'\s+'), ' ').trim();
    return text.runes.length <= max
        ? text
        : String.fromCharCodes(text.runes.take(max));
  }

  static InstanceInfo? fromNodeInfo(String host, Object? json) {
    if (json is! Map) return null;
    final software = json['software'];
    if (software is! Map) return null;
    final metadata = json['metadata'];
    return _build(
      host: host,
      software: software['name'],
      version: software['version'],
      name: metadata is Map ? metadata['nodeName'] : null,
    );
  }

  static InstanceInfo? _build({
    required String host,
    required Object? software,
    required Object? version,
    required Object? name,
  }) {
    final id = software is String ? software.trim().toLowerCase() : '';
    if (!_softwareName.hasMatch(id)) return null;
    return InstanceInfo(
      host: host,
      software: id,
      version: _clean(version, 40),
      name: _clean(name, 60),
    );
  }
}

class _Entry {
  const _Entry(this.info, this.fetchedAt);

  final InstanceInfo info;
  final DateTime fetchedAt;
}

/// Finds out which platform a server runs, once per server.
///
/// Answers are kept on disk for [maxAge] so scrolling the feed or restarting
/// the app does not ask every server again.
class InstanceRepository {
  InstanceRepository._();

  static InstanceRepository instance = InstanceRepository._();

  static const Duration maxAge = Duration(days: 7);
  static const Duration retryAfter = Duration(minutes: 15);
  static const int maxEntries = 1000;
  static const int _maxBytes = 512 * 1024;

  static Directory? _dirOverride;

  /// Points the cache at [dir] and forgets what was loaded (tests only).
  static void useDirectoryForTesting(Directory? dir) {
    _dirOverride = dir;
    instance = InstanceRepository._();
  }

  final LinkedHashMap<String, _Entry> _cache = LinkedHashMap();
  final Map<String, DateTime> _failedAt = {};
  final Map<String, Future<InstanceInfo?>> _inflight = {};
  Future<void>? _loading;
  bool _dirty = false;
  bool _saving = false;

  /// Origin of the server that hosts [actorUrl], or null when it has none.
  static String? originOf(String actorUrl) {
    final uri = Uri.tryParse(actorUrl.trim());
    if (uri == null ||
        uri.host.isEmpty ||
        (uri.scheme != 'https' && uri.scheme != 'http')) {
      return null;
    }
    return uri.origin;
  }

  /// Already known answer, without waiting.
  InstanceInfo? peek(String actorUrl) => _cache[originOf(actorUrl)]?.info;

  Future<InstanceInfo?> lookup(String actorUrl) async {
    final origin = originOf(actorUrl);
    if (origin == null) return null;
    await (_loading ??= _load());

    final now = DateTime.now();
    final cached = _cache[origin];
    if (cached != null && now.difference(cached.fetchedAt) < maxAge) {
      return cached.info;
    }
    final failed = _failedAt[origin];
    if (failed != null && now.difference(failed) < retryAfter) {
      return cached?.info;
    }
    return _inflight[origin] ??=
        _refresh(origin, cached?.info).whenComplete(() {
      // A block body: returning the removed future would wait for itself.
      _inflight.remove(origin);
    });
  }

  Future<InstanceInfo?> _refresh(String origin, InstanceInfo? previous) async {
    InstanceInfo? info;
    try {
      info = await _fetch(Uri.parse(origin)).timeout(CoreHttp.totalTimeout);
    } catch (_) {
      // The badge decorates a post that is already readable: an offline or
      // unusual server only means that there is no badge.
    }
    if (info == null) {
      _failedAt[origin] = DateTime.now();
      return previous;
    }
    _failedAt.remove(origin);
    _cache.remove(origin);
    _cache[origin] = _Entry(info, DateTime.now());
    while (_cache.length > maxEntries) {
      _cache.remove(_cache.keys.first);
    }
    unawaited(_save());
    return info;
  }

  Future<InstanceInfo?> _fetch(Uri origin) async {
    final index = await _getJson(origin.resolve('/.well-known/nodeinfo'));
    final links = index is Map ? index['links'] : null;
    if (links is! List) return null;
    Uri? best;
    var bestRel = '';
    for (final link in links) {
      if (link is! Map) continue;
      final rel = link['rel'];
      final href = link['href'];
      if (rel is! String || href is! String) continue;
      if (!rel.contains('nodeinfo.diaspora.software/ns/schema/')) continue;
      final target = Uri.tryParse(href.trim());
      if (target == null) continue;
      final url = origin.resolveUri(target);
      if (!_sameServer(origin, url)) continue;
      // The schema versions sort as text: 1.0, 1.1, 2.0, 2.1.
      if (best == null || rel.compareTo(bestRel) > 0) {
        best = url;
        bestRel = rel;
      }
    }
    if (best == null) return null;
    return InstanceInfo.fromNodeInfo(origin.host, await _getJson(best));
  }

  /// A server may only speak for itself or for a host in the same domain
  /// (`example.org` and `social.example.org`).
  static bool _sameServer(Uri origin, Uri target) {
    if (target.scheme != origin.scheme && target.scheme != 'https') {
      return false;
    }
    final a = origin.host.toLowerCase();
    final b = target.host.toLowerCase();
    return a == b || a.endsWith('.$b') || b.endsWith('.$a');
  }

  Future<Object?> _getJson(Uri url) async {
    final request = http.Request('GET', url)
      ..headers['Accept'] = 'application/json';
    final response = await CoreHttp.client.send(request);
    final bytes = <int>[];
    await for (final chunk in response.stream) {
      bytes.addAll(chunk);
      if (bytes.length > _maxBytes) return null;
    }
    if (response.statusCode != 200) return null;
    return jsonDecode(utf8.decode(bytes));
  }

  static Future<File> _file() async {
    final dir = _dirOverride ?? await getApplicationSupportDirectory();
    return File('${dir.path}${Platform.pathSeparator}instances.json');
  }

  Future<void> _load() async {
    try {
      final file = await _file();
      if (!await file.exists()) return;
      final json = jsonDecode(await file.readAsString());
      if (json is! Map) return;
      for (final MapEntry(:key, :value) in json.entries) {
        if (key is! String || value is! Map) continue;
        final at = value['at'];
        final info = InstanceInfo._build(
          host: Uri.parse(key).host,
          software: value['software'],
          version: value['version'],
          name: value['name'],
        );
        if (info == null || at is! int) continue;
        _cache[key] = _Entry(info, DateTime.fromMillisecondsSinceEpoch(at));
      }
    } catch (_) {
      // A damaged cache is rebuilt from the servers.
    }
  }

  Future<void> _save() async {
    _dirty = true;
    if (_saving) return;
    _saving = true;
    try {
      while (_dirty) {
        _dirty = false;
        final file = await _file();
        await file.parent.create(recursive: true);
        final tmp = File('${file.path}.tmp');
        await tmp.writeAsString(jsonEncode({
          for (final MapEntry(:key, :value) in _cache.entries)
            key: {
              'software': value.info.software,
              'version': value.info.version,
              'name': value.info.name,
              'at': value.fetchedAt.millisecondsSinceEpoch,
            },
        }));
        await tmp.rename(file.path);
      }
    } catch (_) {
      // Without the file the servers are asked again at the next start.
    } finally {
      _saving = false;
    }
  }
}

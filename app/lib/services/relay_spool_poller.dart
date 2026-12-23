/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:crypto/crypto.dart';
import 'package:http/http.dart' as http;

import '../model/core_config.dart';

/// Lightweight background wake source for the push-only keep-alive service.
///
/// It polls the relay's chat spool cursor over HTTPS and asks the service to
/// start the local core only when new items exist. The core then syncs and
/// shows the real notifications (chat preview, calls, activity) and is stopped
/// again after a short quiet period, so no Rust core and no P2P swarm stay
/// alive while the phone is idle.
class RelaySpoolPoller {
  RelaySpoolPoller({
    required this.config,
    required this.directory,
    required this.onNewItems,
    this.onNewNotifications,
    this.presence,
    this.interval = const Duration(seconds: 15),
    http.Client? client,
  }) : _client = client ?? http.Client();

  final CoreConfig config;
  final Directory directory;
  final Future<void> Function() onNewItems;
  final Future<void> Function(int cursor)? onNewNotifications;

  /// Status shown while the app is open in the background, null when closed.
  final Future<String?> Function()? presence;
  final Duration interval;
  final http.Client _client;

  Timer? _timer;
  bool _started = false;
  bool _polling = false;
  int _lastId = 0;
  int _notificationsCursor = 0;

  String get cursorFileName =>
      'relay_spool_${sha256.convert(utf8.encode('${_endpoint().origin}\n${config.username}'))}.json';

  bool get enabled =>
      config.relayWs.trim().isNotEmpty && config.relayToken.trim().isNotEmpty;

  Future<void> start() async {
    if (_started || !enabled) return;
    _started = true;
    _lastId = await _readCursor();
    await _poll();
    _timer = Timer.periodic(interval, (_) => unawaited(_poll()));
  }

  Future<void> stop() async {
    _started = false;
    _timer?.cancel();
    _timer = null;
    _client.close();
  }

  Uri _endpoint({String? presence}) {
    final ws = Uri.parse(config.relayWs.trim());
    final scheme = switch (ws.scheme) {
      'wss' || 'https' => 'https',
      'ws' || 'http' => 'http',
      _ => 'https',
    };
    return Uri(
      scheme: scheme,
      host: ws.host,
      port: ws.hasPort ? ws.port : null,
      path: '/_fedi3/chat/spool',
      queryParameters: {
        'user': config.username,
        'after': '$_lastId',
        'limit': '50',
        // Only looks for news. Without this the relay would take it for an older
        // client that cannot read post-quantum messages.
        'pq': 'keepalive',
        if (presence != null) 'presence': presence,
      },
    );
  }

  Future<void> _poll() async {
    if (_polling || !_started) return;
    _polling = true;
    try {
      final status = await presence?.call();
      final response = await _client.get(
        _endpoint(presence: status),
        headers: {
          'Authorization': 'Bearer ${config.relayToken}',
          'Accept': 'application/json',
        },
      ).timeout(const Duration(seconds: 15));
      if (response.statusCode != 200) {
        debugPrint('[spool] poll status ${response.statusCode}');
        return;
      }
      final decoded = jsonDecode(response.body);
      if (decoded is! Map) return;
      final latest = decoded['latest_id'];
      final latestId = latest is num ? latest.toInt() : _lastId;
      final items = decoded['items'];
      final hasItems = items is List && items.isNotEmpty;
      // The callback must confirm that a core is running before committing the
      // wake cursor. A failed start must be retried on the next poll.
      final notificationCursor =
          (decoded['notifications_cursor'] as num?)?.toInt() ?? 0;
      final hasNotifications = notificationCursor > _notificationsCursor;
      if (hasItems || hasNotifications) await onNewItems();
      if (hasNotifications) await onNewNotifications?.call(notificationCursor);
      if (!_started) return;
      if (latestId > _lastId || hasNotifications) {
        _lastId = latestId;
        _notificationsCursor = notificationCursor;
        await _writeCursor(latestId);
      }
    } catch (e) {
      debugPrint('[spool] poll failed: $e');
    } finally {
      _polling = false;
    }
  }

  Future<int> _readCursor() async {
    try {
      final file =
          File('${directory.path}${Platform.pathSeparator}$cursorFileName');
      if (!await file.exists()) return 0;
      final raw = jsonDecode(await file.readAsString());
      if (raw is Map && raw['last_id'] is num) {
        _notificationsCursor =
            (raw['notifications_cursor'] as num?)?.toInt() ?? 0;
        return (raw['last_id'] as num).toInt();
      }
    } catch (_) {}
    return 0;
  }

  Future<void> _writeCursor(int id) async {
    try {
      final file =
          File('${directory.path}${Platform.pathSeparator}$cursorFileName');
      final temp = File('${file.path}.tmp');
      await temp.writeAsString(
          jsonEncode(
              {'last_id': id, 'notifications_cursor': _notificationsCursor}),
          flush: true);
      await temp.rename(file.path);
    } catch (_) {}
  }
}

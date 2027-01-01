/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' show min;

import 'package:flutter/foundation.dart';
import 'package:crypto/crypto.dart';
import 'package:http/http.dart' as http;

import '../model/core_config.dart';

enum _Outcome { news, quiet, failed }

/// Lightweight background wake source for the push-only keep-alive service.
///
/// It keeps a request open at the relay, which answers as soon as something
/// arrives, and asks the service to start the local core only then. The core
/// then syncs and shows the real notifications (chat preview, calls, activity)
/// and is stopped again after a short quiet period, so no Rust core and no P2P
/// swarm stay alive while the phone is idle.
///
/// Asking again and again would not do: with the screen off Android stops the
/// timers of the app, while an answer from the network still wakes the phone.
class RelaySpoolPoller {
  RelaySpoolPoller({
    required this.config,
    required this.directory,
    required this.onNewItems,
    this.onNewNotifications,
    this.presence,
    this.interval = const Duration(seconds: 15),
    this.hold = const Duration(seconds: 90),
    http.Client? client,
  })  : _client = client ?? http.Client(),
        _ownsClient = client == null;

  final CoreConfig config;
  final Directory directory;
  final Future<void> Function() onNewItems;
  final Future<void> Function(int cursor)? onNewNotifications;

  /// Status shown while the app is open in the background, null when closed.
  final Future<String?> Function()? presence;

  /// Time between two requests that were not held: after a failure, or with a
  /// relay that answers at once. It doubles at each failure in a row, up to
  /// [_longestPause] times as much.
  final Duration interval;

  /// How long the relay may keep a request open. Each answer turns the radio of
  /// the phone on, so the longer the better; proxies with a limit of 60 seconds
  /// get [_shortHold] instead.
  final Duration hold;

  static const _shortHold = Duration(seconds: 50);
  static const _longestPause = 20;

  /// After this many failures the notifications count as announced: one that the
  /// core cannot read would start it again and again, all day long. They stay on
  /// the relay and come with the next start of the core.
  static const _notificationAttempts = 3;
  http.Client _client;
  final bool _ownsClient;

  bool _started = false;
  Completer<void>? _pause;

  /// The open request was given up for one on another network.
  bool _replaced = false;

  /// A long request did not survive on this network.
  bool _holdShort = false;
  int _failures = 0;
  int _failedNotifications = 0;
  int _lastId = 0;
  int _notificationsCursor = 0;

  String get cursorFileName =>
      'relay_spool_${sha256.convert(utf8.encode('${_endpoint().origin}\n${config.username}'))}.json';

  bool get enabled =>
      config.relayWs.trim().isNotEmpty && config.relayToken.trim().isNotEmpty;

  /// Returns after the first answer, which does not wait for news.
  Future<void> start() async {
    if (_started || !enabled) return;
    _started = true;
    _lastId = await _readCursor();
    final first = await _poll(Duration.zero);
    unawaited(_run(first));
  }

  Future<void> _run(_Outcome last) async {
    var pause = last == _Outcome.failed ? _afterFailure() : Duration.zero;
    while (_started) {
      if (pause > Duration.zero) await _sleep(pause);
      if (!_started) return;
      _replaced = false;
      final asked = Stopwatch()..start();
      final wait = _holdShort && hold > _shortHold ? _shortHold : hold;
      final outcome = await _poll(wait);
      if (outcome != _Outcome.failed) _failures = 0;
      if (outcome == _Outcome.failed &&
          !_replaced &&
          asked.elapsed >= _shortHold) {
        _holdShort = true;
      }
      pause = switch (outcome) {
        _Outcome.news => Duration.zero,
        // A request dropped for a new network is not worth a pause.
        _Outcome.failed => _replaced ? Duration.zero : _afterFailure(),
        // A relay without held requests answers at once.
        _Outcome.quiet => interval - asked.elapsed,
      };
    }
  }

  Duration _afterFailure() {
    final times = 1 << min(_failures++, 10);
    return interval * min(times, _longestPause);
  }

  Future<void> _sleep(Duration time) async {
    final pause = _pause = Completer<void>();
    final timer = Timer(time, () {
      if (!pause.isCompleted) pause.complete();
    });
    await pause.future;
    timer.cancel();
  }

  /// The open request can wait forever, for example after a change of network, so
  /// it is replaced by a new one.
  void askAgain() {
    if (!_started) return;
    _holdShort = false;
    _failures = 0;
    if (_ownsClient) {
      final old = _client;
      _replaced = true;
      _client = http.Client();
      old.close();
    }
    _wakeUp();
  }

  void _wakeUp() {
    final pause = _pause;
    if (pause != null && !pause.isCompleted) pause.complete();
  }

  Future<void> stop() async {
    _started = false;
    _wakeUp();
    _client.close();
  }

  Uri _endpoint({String? presence, Duration wait = Duration.zero}) {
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
        if (wait > Duration.zero) 'wait': '${wait.inSeconds}',
      },
    );
  }

  Future<_Outcome> _poll(Duration wait) async {
    try {
      final status = await presence?.call();
      final response = await _client.get(
        _endpoint(presence: status, wait: wait),
        headers: {
          'Authorization': 'Bearer ${config.relayToken}',
          'Accept': 'application/json',
        },
      ).timeout(wait + const Duration(seconds: 15));
      if (response.statusCode != 200) {
        debugPrint('[spool] poll status ${response.statusCode}');
        return _Outcome.failed;
      }
      final decoded = jsonDecode(response.body);
      if (decoded is! Map) return _Outcome.failed;
      final latest = decoded['latest_id'];
      final latestId = latest is num ? latest.toInt() : _lastId;
      final items = decoded['items'];
      final hasItems = items is List && items.any(_fromOthers);
      // The callback must confirm that a core is running before committing the
      // wake cursor. A failed start must be retried on the next poll.
      final notificationCursor =
          (decoded['notifications_cursor'] as num?)?.toInt() ?? 0;
      final hasNotifications = notificationCursor > _notificationsCursor;
      if (hasItems || hasNotifications) await onNewItems();
      if (hasNotifications) {
        try {
          await onNewNotifications?.call(notificationCursor);
        } catch (_) {
          if (++_failedNotifications < _notificationAttempts) rethrow;
          debugPrint('[spool] notifications left for the next start');
        }
        _failedNotifications = 0;
      }
      if (!_started) return _Outcome.quiet;
      if (latestId > _lastId || hasNotifications) {
        _lastId = latestId;
        _notificationsCursor = notificationCursor;
        await _writeCursor(latestId);
        return _Outcome.news;
      }
      return _Outcome.quiet;
    } catch (e) {
      debugPrint('[spool] poll failed: $e');
      return _Outcome.failed;
    }
  }

  /// What the user wrote on another device is read when the app opens, as with
  /// push: it is no reason to start the core.
  bool _fromOthers(Object? item) {
    final envelope = item is Map ? item['envelope'] : null;
    return envelope is! Map || envelope['sender_actor'] != _self;
  }

  String get _self =>
      '${config.publicBaseUrl.trim().replaceFirst(RegExp(r'/+$'), '')}'
      '/users/${config.username}';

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

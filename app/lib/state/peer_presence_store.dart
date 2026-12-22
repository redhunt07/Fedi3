import '../services/app_activity.dart';
/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/foundation.dart';

import '../core/core_api.dart';
import '../model/core_config.dart';

enum PresenceStatus { online, busy, afk, offline }

PresenceStatus presenceFromString(String? raw) {
  switch (raw?.trim().toLowerCase()) {
    case 'online':
      return PresenceStatus.online;
    case 'busy':
      return PresenceStatus.busy;
    case 'afk':
      return PresenceStatus.afk;
    default:
      return PresenceStatus.offline;
  }
}

String presenceStatusName(PresenceStatus status) => status.name;

class PeerPresenceStore {
  PeerPresenceStore._({CoreApi Function(CoreConfig)? createApi})
      : _createApi = createApi ?? ((config) => CoreApi(config: config));

  @visibleForTesting
  factory PeerPresenceStore.forTesting(
          CoreApi Function(CoreConfig) createApi) =>
      PeerPresenceStore._(createApi: createApi);

  final CoreApi Function(CoreConfig) _createApi;

  static final PeerPresenceStore instance = PeerPresenceStore._();

  /// Presence keyed by the complete ActivityPub actor URL. Values expire after [ttl].
  final ValueNotifier<Map<String, PresenceStatus>> statusByActor =
      ValueNotifier(const {});

  /// Status the local user shows and publishes: the one selected with
  /// [start]/[setSelfStatus], or busy while [setAutoBusy] is on.
  final ValueNotifier<PresenceStatus> selfStatus =
      ValueNotifier(PresenceStatus.offline);

  PresenceStatus _chosen = PresenceStatus.offline;
  bool _autoBusy = false;

  /// Status the user selected, ignoring the automatic busy state.
  PresenceStatus get chosenStatus => _chosen;

  /// An online user is shown busy during calls, lives, stories and reels.
  /// Away and offline are explicit choices and stay as they are.
  PresenceStatus get _effective => _autoBusy && _chosen == PresenceStatus.online
      ? PresenceStatus.busy
      : _chosen;

  static const Duration ttl = Duration(seconds: 150);
  static const Duration pollInterval = Duration(seconds: 15);
  static const Duration heartbeatInterval = Duration(seconds: 60);

  CoreConfig? _config;
  Timer? _poll;
  Timer? _heartbeat;
  bool _loading = false;
  bool _setting = false;
  bool _dirty = false;

  void start(CoreConfig config, {String selfStatus = 'online'}) {
    final sameConfig = _config?.publicBaseUrl == config.publicBaseUrl &&
        _config?.relayWs == config.relayWs &&
        _config?.username == config.username &&
        _config?.bind == config.bind &&
        _config?.internalToken == config.internalToken;
    _config = config;
    _chosen = presenceFromString(selfStatus);
    this.selfStatus.value = _effective;
    if (sameConfig && _poll != null) return;
    _poll?.cancel();
    _heartbeat?.cancel();
    _poll = AppActivity.periodic(pollInterval, (_) => refresh());
    _heartbeat =
        AppActivity.periodic(heartbeatInterval, (_) => _heartbeatTick());
    _publishSelf();
    refresh();
  }

  void stop() {
    _poll?.cancel();
    _poll = null;
    _heartbeat?.cancel();
    _heartbeat = null;
    _config = null;
    statusByActor.value = const {};
  }

  Future<void> setSelfStatus(PresenceStatus status) async {
    _chosen = status;
    await _apply();
  }

  /// Turns the automatic busy state on or off (calls, lives, stories, reels).
  Future<void> setAutoBusy(bool busy) async {
    if (_autoBusy == busy) return;
    _autoBusy = busy;
    await _apply();
  }

  Future<void> _apply() async {
    final status = _effective;
    selfStatus.value = status;
    final config = _config;
    if (config == null) return;
    if (_setting) {
      // A publish is in flight; it re-publishes the latest status when done.
      _dirty = true;
      return;
    }
    _setting = true;
    try {
      do {
        _dirty = false;
        await _createApi(config).setPresence(presenceStatusName(_effective));
      } while (_dirty);
      await refresh();
    } catch (_) {
      // Best-effort: the local state still reflects the chosen status and the
      // heartbeat publishes it again.
    } finally {
      _setting = false;
      _dirty = false;
    }
  }

  Future<void> _publishSelf() async {
    final config = _config;
    if (config == null) return;
    try {
      await _createApi(config)
          .setPresence(presenceStatusName(selfStatus.value));
    } catch (_) {
      // Ignore: the periodic heartbeat retries.
    }
  }

  Future<void> _heartbeatTick() async {
    await _publishSelf();
    await refresh();
  }

  Future<void> refresh() async {
    if (_loading) return;
    final config = _config;
    if (config == null) return;
    _loading = true;
    try {
      final api = _createApi(config);
      // The relay directory is optional. A failed directory request must not
      // discard presence received directly from P2P contacts (or vice versa).
      Future<Map<String, dynamic>> optional(
          Future<Map<String, dynamic>> request) async {
        try {
          return await request;
        } catch (_) {
          return const {};
        }
      }

      final snapshots = await Future.wait([
        optional(api.fetchRelayPeers(limit: 500)),
        optional(api.fetchPresence()),
      ]);
      if (!identical(config, _config)) return;
      final relay = snapshots[0];
      final presence = snapshots[1];
      final next = <String, PresenceStatus>{};

      // Relay directory: online/offline fallback for Fedi3 accounts.
      final relayItems = relay['items'];
      if (relayItems is List) {
        for (final it in relayItems) {
          if (it is! Map) continue;
          final actor = presenceActorKey(it['actor_url'] as String?);
          if (actor.isEmpty) continue;
          // Several devices can advertise the same account.
          if (it['online'] == true || !next.containsKey(actor)) {
            next[actor] = it['online'] == true
                ? PresenceStatus.online
                : PresenceStatus.offline;
          }
        }
      }

      // Explicit presence sent by Fedi3 peers (cross-relay chat contacts).
      final now = DateTime.now().millisecondsSinceEpoch;
      final presenceItems = presence['items'];
      if (presenceItems is List) {
        for (final it in presenceItems) {
          if (it is! Map) continue;
          final actor = presenceActorKey(it['actor_id'] as String?);
          if (actor.isEmpty) continue;
          final status = presenceFromString(it['status'] as String?);
          final updated = (it['updated_at_ms'] as num?)?.toInt() ?? 0;
          final fresh = now - updated <= ttl.inMilliseconds;
          if (!fresh) {
            if (!next.containsKey(actor)) {
              next[actor] = PresenceStatus.offline;
            }
            continue;
          }
          next[actor] = status;
        }
      }

      final selfActor = presenceActorKey(presence['self_actor'] as String?);
      if (selfActor.isNotEmpty) {
        next[selfActor] = selfStatus.value;
      }

      if (!mapEquals(next, statusByActor.value)) {
        statusByActor.value = next;
      }
    } catch (_) {
      // Best-effort: keep existing state if refresh fails.
    } finally {
      _loading = false;
    }
  }

  PresenceStatus statusFor(String? actorUrl) {
    final key = presenceActorKey(actorUrl);
    return statusByActor.value[key] ?? PresenceStatus.offline;
  }
}

/// Usernames alone cannot establish a federated identity. Preserve path casing.
String presenceActorKey(String? input) {
  final uri = Uri.tryParse(input?.trim() ?? '');
  if (uri == null ||
      !{'http', 'https'}.contains(uri.scheme) ||
      uri.host.isEmpty) {
    return '';
  }
  return uri.replace(path: uri.path.replaceAll(RegExp(r'/+$'), '')).toString();
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart';

import '../core/core_api.dart';
import '../model/core_config.dart';
import '../model/ui_prefs.dart';
import '../state/app_state.dart';

/// The first copy of an account to a device that was just linked. While it lasts
/// the app shows its progress instead of the home, and nothing alerts.
class InitialSync {
  InitialSync._();

  static Future<void>? _import;

  /// The chats inside the pairing package are still being stored.
  static bool get importing => _import != null;

  /// Until when each conversation was read, for the pairing package.
  static Map<String, int> chatsRead(UiPrefs prefs) => {
        for (final id in prefs.chatThreadSeenMs.keys)
          id: prefs.threadSeenMs(id),
        if (prefs.chatSeenBaselineMs > 0) _baseline: prefs.chatSeenBaselineMs,
      };
  static const _baseline = '*';

  /// [chatsRead] is what the other device had read. Without it, as after a manual
  /// login, everything that is already there counts as read.
  static Future<void> begin(AppState app, Object? chatsRead) {
    final now = DateTime.now().millisecondsSinceEpoch;
    final read = <String, int>{
      if (chatsRead is Map)
        for (final entry in chatsRead.entries)
          if (entry.value is num)
            entry.key.toString(): (entry.value as num).toInt(),
    };
    final baseline = read.remove(_baseline) ?? 0;
    return app.updatePrefs((prefs) => prefs.copyWith(
          deviceSyncPending: true,
          lastChatSeenMs: now,
          lastNotificationsSeenMs: now,
          chatThreadSeenMs: read,
          chatSeenBaselineMs: chatsRead is Map ? baseline : now,
        ));
  }

  static Future<void> end(AppState app) async {
    if (!app.prefs.deviceSyncPending) return;
    await app.updatePrefs((prefs) => prefs.copyWith(deviceSyncPending: false));
  }

  /// Best effort: without it the history comes from the relay and the other devices.
  static void importSnapshot(CoreConfig config, Map<String, dynamic> snapshot) {
    late final Future<void> running;
    running = CoreApi(
      config: config,
      totalTimeout: const Duration(seconds: 120),
    ).importChatSnapshot(snapshot).then<void>((_) {}, onError: (Object e) {
      debugPrint('Fedi3 pairing: chat snapshot import failed: $e');
    }).whenComplete(() {
      if (identical(_import, running)) _import = null;
    });
    _import = running;
  }
}

/// What the core says about the copy.
class SyncStatus {
  const SyncStatus({
    required this.done,
    required this.percent,
    required this.steps,
    required this.failed,
  });

  factory SyncStatus.fromJson(Map<String, dynamic> json) => SyncStatus(
        done: json['done'] == true,
        percent: _int(json['percent']).clamp(0, 100),
        steps: [
          for (final name in ['account', 'chat', 'history'])
            if (json[name] case final Map step)
              SyncStep(
                name: name,
                done: step['done'] == true,
                items: _int(step['items']),
              ),
        ],
        failed: (json['error']?.toString() ?? '').isNotEmpty,
      );

  static int _int(Object? value) => value is num ? value.toInt() : 0;

  final bool done;
  final int percent;
  final List<SyncStep> steps;

  /// The relay did not answer: the core tries again by itself.
  final bool failed;
}

class SyncStep {
  const SyncStep({required this.name, required this.done, required this.items});

  final String name;
  final bool done;
  final int items;
}

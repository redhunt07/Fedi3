/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import '../core/core_api.dart';

/// The relay kept ready to take over.
class BackupRelayStatus {
  const BackupRelayStatus({
    required this.base,
    required this.state,
    this.checkedAt,
    this.reachableNow,
  });

  final String base;

  /// `reserved`, `taken`, `closed`, `unreachable` or `unknown` (not asked yet).
  final String state;
  final DateTime? checkedAt;

  /// Only after a probe: whether it answered just now.
  final bool? reachableNow;

  bool get reserved => state == 'reserved';
}

DateTime? _time(Object? ms) => ms is num && ms > 0
    ? DateTime.fromMillisecondsSinceEpoch(ms.toInt())
    : null;

/// How exposed the account is to the loss of its relay.
class ResilienceStatus {
  const ResilienceStatus({
    required this.primaryBase,
    required this.primaryConnected,
    this.downFor,
    this.primaryReachableNow,
    this.backup,
    this.oldRelayPending,
  });

  /// A relay may be restarting or the network may be changing: only a longer
  /// silence is worth a proposal to leave.
  static const outageAfter = Duration(minutes: 30);

  final String primaryBase;
  final bool primaryConnected;

  /// How long the relay has not answered this device while the core was running;
  /// null while connected.
  final Duration? downFor;
  final bool? primaryReachableNow;
  final BackupRelayStatus? backup;

  /// A previous relay that still has to learn where the account moved.
  final String? oldRelayPending;

  /// A relay that answers a probe is not gone: the connection is still being
  /// opened, as in the first seconds after the app starts.
  bool get relayLooksGone =>
      !primaryConnected &&
      primaryReachableNow != true &&
      downFor != null &&
      downFor! >= outageAfter;

  /// The relay is silent, the backup answers: it is the relay, not the device.
  bool get shouldOfferBackup =>
      relayLooksGone &&
      primaryReachableNow == false &&
      backup != null &&
      backup!.reserved &&
      backup!.reachableNow == true;

  static ResilienceStatus fromJson(Map<String, dynamic> json) {
    final primary = (json['primary'] as Map?) ?? const {};
    final backup = json['backup'];
    final pending = json['old_relay_pending'];
    final down = primary['down_for_secs'];
    return ResilienceStatus(
      primaryBase: primary['base']?.toString() ?? '',
      primaryConnected: primary['connected'] == true,
      downFor: down is num ? Duration(seconds: down.toInt()) : null,
      primaryReachableNow: primary['reachable_now'] as bool?,
      backup: backup is Map
          ? BackupRelayStatus(
              base: backup['base']?.toString() ?? '',
              state: backup['state']?.toString() ?? 'unknown',
              checkedAt: _time(backup['checked_ms']),
              reachableNow: backup['reachable_now'] as bool?,
            )
          : null,
      oldRelayPending: pending is Map ? pending['old_base']?.toString() : null,
    );
  }

  /// Reads the status; when the relay has been silent for a while, asks again
  /// with a live probe of the relays.
  static Future<ResilienceStatus> load(CoreApi api) async {
    final status = fromJson(await api.fetchResilience());
    if (!status.relayLooksGone) return status;
    return fromJson(await api.fetchResilience(probe: true));
  }
}

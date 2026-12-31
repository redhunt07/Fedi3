/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/model/core_config.dart';
import 'package:fedi3/services/relay_resilience.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/test_config.dart';

Map<String, dynamic> _status({
  bool connected = false,
  int? downForSecs,
  bool? primaryUp,
  String? backupState,
  bool? backupUp,
}) =>
    {
      'primary': {
        'base': 'https://example.test',
        'connected': connected,
        'down_for_secs': downForSecs,
        if (primaryUp != null) 'reachable_now': primaryUp,
      },
      'backup': backupState == null
          ? null
          : {
              'base': 'https://backup.test',
              'state': backupState,
              'checked_ms': 1794100000000,
              if (backupUp != null) 'reachable_now': backupUp,
            },
      'anchor': null,
      'old_relay_pending': null,
    };

void main() {
  group('backup relay in the configuration', () {
    final withBackup = buildTestConfig().copyWith(
      backupRelayUrl: 'https://backup.test',
      backupRelayWs: 'wss://backup.test',
      backupRelayToken: 'backup-token-0123456789',
    );

    test('round-trips and reaches the core', () {
      final decoded =
          CoreConfig.fromJson(jsonDecode(jsonEncode(withBackup.toJson())));
      expect(decoded.hasBackupRelay, isTrue);
      expect(decoded.toCoreStartJson()['backup_relay'], {
        'public_base_url': 'https://backup.test',
        'relay_ws': 'wss://backup.test',
        'relay_token': 'backup-token-0123456789',
      });
      expect(buildTestConfig().toCoreStartJson().containsKey('backup_relay'),
          isFalse);
    });

    test('moving to it keeps the old relay as the one being left', () {
      final moved = withBackup.movedToBackupRelay()!;
      expect(moved.publicBaseUrl, 'https://backup.test');
      expect(moved.relayWs, 'wss://backup.test');
      expect(moved.relayToken, 'backup-token-0123456789');
      expect(moved.previousPublicBaseUrl, 'https://example.test');
      expect(moved.previousRelayToken, 'relay-token-0123456789abcdef');
      // Without a domain of its own the address follows the relay.
      expect(moved.domain, 'backup.test');
      // The relay that took over is no longer a backup.
      expect(moved.hasBackupRelay, isFalse);
      expect(buildTestConfig().movedToBackupRelay(), isNull);
    });

    test('with an own domain the address stays', () {
      // Only set by hand in the configuration: the app has no screen for it.
      final own = withBackup.copyWith(
          anchorActorUrl: 'https://alice.example', domain: 'alice.example');
      final moved = own.movedToBackupRelay()!;
      expect(moved.domain, 'alice.example');
      expect(moved.anchorActorUrl, 'https://alice.example');
    });

    test('a guided move to another relay keeps the backup', () {
      final moved = withBackup.movedToRelay(
          publicUrl: 'https://third.test/',
          wsUrl: 'wss://third.test',
          token: 'third-token-0123456789');
      expect(moved.publicBaseUrl, 'https://third.test');
      expect(moved.backupRelayUrl, 'https://backup.test');
    });
  });

  group('when to offer the backup relay', () {
    test('a short silence is not an outage', () {
      final s = ResilienceStatus.fromJson(_status(
          downForSecs: 600,
          primaryUp: false,
          backupState: 'reserved',
          backupUp: true));
      expect(s.relayLooksGone, isFalse);
      expect(s.shouldOfferBackup, isFalse);
    });

    test('silent relay, answering backup: offer it', () {
      final s = ResilienceStatus.fromJson(_status(
          downForSecs: 3600,
          primaryUp: false,
          backupState: 'reserved',
          backupUp: true));
      expect(s.relayLooksGone, isTrue);
      expect(s.shouldOfferBackup, isTrue);
      expect(s.downFor, const Duration(hours: 1));
    });

    test('a relay that answers is not gone, whatever the last connection', () {
      final s = ResilienceStatus.fromJson(
          _status(downForSecs: 9 * 3600, primaryUp: true));
      expect(s.relayLooksGone, isFalse);
      expect(s.shouldOfferBackup, isFalse);
    });

    test('nothing answers: it is the device, not the relay', () {
      final s = ResilienceStatus.fromJson(_status(
          downForSecs: 3600,
          primaryUp: false,
          backupState: 'reserved',
          backupUp: false));
      expect(s.shouldOfferBackup, isFalse);
    });

    test('the relay answers over HTTP: only the tunnel is down', () {
      final s = ResilienceStatus.fromJson(_status(
          downForSecs: 3600,
          primaryUp: true,
          backupState: 'reserved',
          backupUp: true));
      expect(s.shouldOfferBackup, isFalse);
    });

    test('a name that is not reserved there is not offered', () {
      final s = ResilienceStatus.fromJson(_status(
          downForSecs: 3600,
          primaryUp: false,
          backupState: 'taken',
          backupUp: true));
      expect(s.shouldOfferBackup, isFalse);
    });

    test('never connected or connected: nothing to say', () {
      expect(ResilienceStatus.fromJson(_status()).relayLooksGone, isFalse);
      expect(ResilienceStatus.fromJson(_status(connected: true)).relayLooksGone,
          isFalse);
    });
  });
}

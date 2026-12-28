/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:io';
import 'dart:math';

import 'package:crypto/crypto.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'config_store.dart';

/// The device key exists (its marker is on disk) but the system credential
/// store did not return it. Starting the core without it would fail, and
/// creating another one would make the encrypted account key unreadable.
class DeviceKeyUnavailable implements Exception {
  const DeviceKeyUnavailable(this.reason);
  final String reason;

  @override
  String toString() => 'The key that protects this account is locked in the '
      'system credential store ($reason). Unlock your keyring and restart '
      'Fedi3, or restore the account from a backup. Nothing was changed.';
}

/// Key that the core uses to encrypt the account's private key on disk.
///
/// On computers and iOS it lives only in the system credential store (Windows
/// Credential Manager, the Linux keyring, the macOS/iOS keychain), under one
/// fixed entry that is written once and never replaced. A small marker next to
/// the configuration records that the key exists and a fingerprint of it, so a
/// credential store that comes back empty or with another value is reported
/// instead of being answered with a new key.
///
/// On Android the key is kept by `DeviceKey.kt`, wrapped by the Android
/// Keystore and reachable from both Flutter engines; the credential-store
/// plugin is not reliable in the keep-alive engine.
class DeviceKey {
  DeviceKey._();

  static const vaultEntry = 'fedi3.device_key.v1';
  static const _markerName = 'device_key.json';

  static File markerFile() => ConfigStore.siblingFile(_markerName);

  static String _fingerprint(String key) =>
      sha256.convert(utf8.encode('fedi3-device-key:$key')).toString();

  static String? _markerFingerprint(File file) {
    try {
      if (!file.existsSync()) return null;
      final json = jsonDecode(file.readAsStringSync());
      final value = json is Map ? json['fingerprint'] : null;
      // An unreadable marker still means that a key was created.
      return value is String && value.isNotEmpty ? value : '';
    } catch (_) {
      return '';
    }
  }

  static void _writeMarker(File file, String key) {
    ConfigStore.writePrivateFile(
      file,
      jsonEncode({'v': 1, 'fingerprint': _fingerprint(key)}),
    );
  }

  static const _android = MethodChannel('org.fedi3.client/device_key');

  /// Tests stand in for the Android Keystore.
  @visibleForTesting
  static Future<String?> Function()? androidKeyForTesting;

  static Future<String?> _androidKey() async {
    final fake = androidKeyForTesting;
    if (fake != null) return fake();
    try {
      final bytes = await _android.invokeMethod<Uint8List>('obtain');
      return bytes == null ? null : base64Encode(bytes);
    } on PlatformException catch (error) {
      throw DeviceKeyUnavailable(error.message ?? error.code);
    } catch (_) {
      // No channel in this engine. The core itself refuses an encrypted key
      // that comes without the device key, and never replaces it.
      return null;
    }
  }

  /// Base64 of the 32-byte key to pass to the core as `storage_key_b64`.
  ///
  /// Returns null on a device whose credential store has never worked. The
  /// core then stores its keys as before. Throws [DeviceKeyUnavailable] when
  /// the key exists but cannot be read.
  static Future<String?> forCoreStart() async {
    if (ConfigStore.runsOnAndroid) return _androidKey();
    // Resolved before the first await: the marker must land next to the
    // configuration this start belongs to, whatever happens meanwhile.
    final marker = markerFile();
    final expected = _markerFingerprint(marker);
    String? stored;
    try {
      stored = await ConfigStore.readVaultEntry(vaultEntry);
    } catch (error) {
      if (expected != null) throw DeviceKeyUnavailable('$error');
      return null;
    }
    if (stored != null && stored.isNotEmpty) {
      if (expected == null || expected.isEmpty) {
        // The marker was lost (or damaged) while the key survived.
        try {
          _writeMarker(marker, stored);
        } catch (_) {}
      } else if (expected != _fingerprint(stored)) {
        throw const DeviceKeyUnavailable('it holds a different key');
      }
      return stored;
    }
    if (expected != null) {
      throw const DeviceKeyUnavailable('the entry is missing');
    }
    try {
      final random = Random.secure();
      final created =
          base64Encode(List<int>.generate(32, (_) => random.nextInt(256)));
      await ConfigStore.writeVaultEntry(vaultEntry, created);
      if (await ConfigStore.readVaultEntry(vaultEntry) != created) return null;
      // The marker comes last: the core only receives a key that was read
      // back from the credential store.
      _writeMarker(marker, created);
      return created;
    } catch (_) {
      return null;
    }
  }
}

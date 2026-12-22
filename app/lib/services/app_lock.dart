/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:io';
import 'dart:isolate';
import 'dart:math';

import 'package:crypto/crypto.dart' as crypto;
import 'package:cryptography/cryptography.dart';
import 'package:flutter/foundation.dart';

import '../state/config_store.dart';

enum PinCheck { ok, wrong, wait }

/// PIN that covers the interface of this device.
///
/// It keeps out somebody who picks up the unlocked phone; it does not encrypt
/// the files of the app. The verifier is a private file and not a keystore
/// entry on purpose: a keystore that stops working must not lock people out.
class AppLock extends ChangeNotifier {
  AppLock({File? file, this.iterations = 60000, DateTime Function()? now})
      : _fileOverride = file,
        _now = now ?? DateTime.now;

  static final AppLock instance = AppLock();

  static const minPinLength = 4;
  static const maxPinLength = 8;
  static const timeoutChoices = [0, 1, 5, 15];
  static const _freeAttempts = 5;

  final File? _fileOverride;
  final int iterations;
  final DateTime Function() _now;

  Map<String, dynamic>? _data;
  bool _locked = false;

  bool get enabled => _data != null;
  bool get locked => enabled && _locked;
  int get pinLength => (_data?['length'] as num?)?.toInt() ?? minPinLength;
  bool get biometric => _data?['biometric'] == true;
  int get timeoutMinutes => (_data?['timeout_minutes'] as num?)?.toInt() ?? 1;

  /// How long to wait before the next attempt.
  Duration get waitTime {
    final until = (_data?['wait_until_ms'] as num?)?.toInt() ?? 0;
    final left = until - _now().millisecondsSinceEpoch;
    return left <= 0 ? Duration.zero : Duration(milliseconds: left);
  }

  File get _file => _fileOverride ?? ConfigStore.siblingFile('app_lock.json');

  /// Reads the settings and starts locked when there is a PIN.
  void load() {
    _data = _read();
    _locked = enabled;
    notifyListeners();
  }

  /// For the background isolate, which has no lock state of its own.
  bool get enabledOnDisk => _read() != null;

  Map<String, dynamic>? _read() {
    try {
      final json = jsonDecode(_file.readAsStringSync());
      if (json is Map<String, dynamic> &&
          json['salt'] is String &&
          json['hash'] is String) {
        return json;
      }
    } catch (_) {
      // Missing or unreadable: no lock.
    }
    return null;
  }

  Future<void> setPin(String pin) async {
    if (!RegExp('^\\d{$minPinLength,$maxPinLength}\$').hasMatch(pin)) {
      throw ArgumentError('invalid PIN');
    }
    final random = Random.secure();
    final salt = List<int>.generate(16, (_) => random.nextInt(256));
    final hash = await _derive(pin, salt, iterations);
    _data = {
      'timeout_minutes': timeoutMinutes,
      'biometric': biometric,
      'length': pin.length,
      'iterations': iterations,
      'salt': base64Encode(salt),
      'hash': base64Encode(hash),
    };
    _locked = false;
    _write();
    notifyListeners();
  }

  /// Checks [pin]; wrong attempts slow the next ones down, also after a
  /// restart of the app.
  Future<PinCheck> check(String pin) async {
    final data = _data;
    if (data == null) return PinCheck.ok;
    if (waitTime > Duration.zero) return PinCheck.wait;
    final hash = await _derive(
      pin,
      base64Decode(data['salt'] as String),
      (data['iterations'] as num?)?.toInt() ?? iterations,
    );
    final expected = base64Decode(data['hash'] as String);
    if (crypto.Digest(hash) == crypto.Digest(expected)) {
      if (data.remove('failed') != null) {
        data.remove('wait_until_ms');
        _write();
      }
      return PinCheck.ok;
    }
    final failed = ((data['failed'] as num?)?.toInt() ?? 0) + 1;
    data['failed'] = failed;
    if (failed >= _freeAttempts) {
      final seconds = min(900, 30 * (1 << min(10, failed - _freeAttempts)));
      data['wait_until_ms'] =
          _now().add(Duration(seconds: seconds)).millisecondsSinceEpoch;
    }
    _write();
    notifyListeners();
    return PinCheck.wrong;
  }

  void setBiometric(bool value) => _set('biometric', value);

  void setTimeoutMinutes(int value) => _set('timeout_minutes', value);

  void lock() {
    if (!enabled || _locked) return;
    _locked = true;
    notifyListeners();
  }

  void unlock() {
    if (!_locked) return;
    _locked = false;
    notifyListeners();
  }

  /// Removes the PIN: the user turned it off or signed out.
  void clear() {
    _data = null;
    _locked = false;
    try {
      final file = _file;
      if (file.existsSync()) file.deleteSync();
    } catch (e) {
      debugPrint('[app lock] not removed: $e');
    }
    notifyListeners();
  }

  void _set(String key, Object value) {
    final data = _data;
    if (data == null) return;
    data[key] = value;
    _write();
    notifyListeners();
  }

  void _write() => ConfigStore.writePrivateFile(_file, jsonEncode(_data));

  static Future<List<int>> _derive(
    String pin,
    List<int> salt,
    int iterations,
  ) {
    Future<List<int>> run() async {
      final key = await Pbkdf2(
        macAlgorithm: Hmac.sha256(),
        iterations: iterations,
        bits: 256,
      ).deriveKeyFromPassword(password: pin, nonce: salt);
      return key.extractBytes();
    }

    // The default cost takes long enough to freeze an animation.
    return iterations < 1000 ? run() : Isolate.run(run);
  }
}

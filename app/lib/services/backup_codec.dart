/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:isolate';

import 'package:cryptography/cryptography.dart';

import '../model/core_config.dart';
import '../model/ui_prefs.dart';

class BackupBundle {
  BackupBundle({required this.config, required this.prefs});

  final CoreConfig config;
  final UiPrefs prefs;
}

/// The passphrase does not open the backup, or the file has been changed.
class BackupPassphraseException extends FormatException {
  const BackupPassphraseException()
      : super('Wrong passphrase or damaged backup');
}

class BackupCodec {
  static const int version = 1;

  static String encode({required CoreConfig config, required UiPrefs prefs}) {
    final data = {
      'v': version,
      'coreConfig': config.toJson(),
      'uiPrefs': prefs.toJson(),
    };
    return const JsonEncoder.withIndent('  ').convert(data);
  }

  static BackupBundle decode(String raw) {
    final txt = raw.trim();
    if (txt.isEmpty) throw const FormatException('empty');
    final json = jsonDecode(txt);
    if (json is! Map) throw const FormatException('invalid json');

    // AM-06/H-56: reject backups written by a newer app instead of silently
    // dropping unknown fields.
    final rawVersion = json['v'];
    if (rawVersion is! num) {
      throw const FormatException('missing backup version');
    }
    final version = rawVersion.toInt();
    if (version > BackupCodec.version) {
      throw FormatException(
          'unsupported backup version: $version (max ${BackupCodec.version})');
    }

    final cfgJson = (json['coreConfig'] as Map?)?.cast<String, dynamic>();
    final prefsJson = (json['uiPrefs'] as Map?)?.cast<String, dynamic>();
    if (cfgJson == null || prefsJson == null) {
      throw const FormatException('missing sections');
    }

    final config = CoreConfig.fromJson(cfgJson);
    // Without these the core would start as somebody else.
    if (config.username.isEmpty ||
        config.publicBaseUrl.isEmpty ||
        config.relayWs.isEmpty ||
        config.relayToken.isEmpty) {
      throw const FormatException('the backup holds no account');
    }
    return BackupBundle(
      config: config,
      prefs: UiPrefs.fromJson(prefsJson),
    );
  }

  static const minPassphrase = 12;
  static const _iterations = 600000;
  static const _aad = [70, 101, 100, 105, 51, 45, 118, 50];

  static Future<String> encodeEncrypted(
      {required CoreConfig config,
      required UiPrefs prefs,
      required String passphrase}) async {
    if (passphrase.length < minPassphrase) {
      throw const FormatException('Use a passphrase of at least 12 characters');
    }
    final clear = encode(config: config, prefs: prefs);
    // Deriving the key takes seconds on a phone.
    return Isolate.run(() => _seal(clear, passphrase));
  }

  static Future<String> _seal(String clear, String passphrase) async {
    final algorithm = AesGcm.with256bits();
    final salt = algorithm.newNonce() + algorithm.newNonce().take(4).toList();
    final key = await Pbkdf2(
            macAlgorithm: Hmac.sha256(), iterations: _iterations, bits: 256)
        .deriveKey(secretKey: SecretKey(utf8.encode(passphrase)), nonce: salt);
    final box =
        await algorithm.encrypt(utf8.encode(clear), secretKey: key, aad: _aad);
    return jsonEncode({
      'v': 2,
      'scope': 'settings',
      'kdf': 'pbkdf2-sha256',
      'iterations': _iterations,
      'salt': base64Encode(salt),
      'nonce': base64Encode(box.nonce),
      'ciphertext': base64Encode(box.cipherText),
      'mac': base64Encode(box.mac.bytes)
    });
  }

  static Future<BackupBundle> decodeEncrypted(String raw,
      {required String passphrase}) async {
    if (raw.length > 8 * 1024 * 1024) {
      throw const FormatException('Backup too large');
    }
    if (!isEncrypted(raw)) return decode(raw);
    return decode(await Isolate.run(() => _open(raw, passphrase)));
  }

  /// Whether [raw] needs a passphrase. Backups of the first versions do not.
  static bool isEncrypted(String raw) {
    final json = jsonDecode(raw.trim());
    if (json is! Map) throw const FormatException('invalid json');
    return json['v'] != 1;
  }

  static Future<String> _open(String raw, String passphrase) async {
    final envelope = jsonDecode(raw.trim()) as Map;
    if (envelope['v'] != 2 ||
        envelope['kdf'] != 'pbkdf2-sha256' ||
        envelope['iterations'] != _iterations ||
        envelope['scope'] != 'settings') {
      throw const FormatException('Unsupported backup format');
    }
    List<int> field(String name) {
      final value = envelope[name];
      if (value is! String) throw FormatException('missing $name');
      return base64Decode(value);
    }

    final salt = field('salt'), nonce = field('nonce'), mac = field('mac');
    if (salt.length != 16 || nonce.length != 12 || mac.length != 16) {
      throw const FormatException('Invalid backup parameters');
    }
    try {
      final key = await Pbkdf2(
              macAlgorithm: Hmac.sha256(), iterations: _iterations, bits: 256)
          .deriveKey(
              secretKey: SecretKey(utf8.encode(passphrase)), nonce: salt);
      final clear = await AesGcm.with256bits().decrypt(
          SecretBox(field('ciphertext'), nonce: nonce, mac: Mac(mac)),
          secretKey: key,
          aad: _aad);
      return utf8.decode(clear);
    } on SecretBoxAuthenticationError {
      throw const BackupPassphraseException();
    }
  }

  static String suggestedFileName(CoreConfig config) {
    String safe(String s) {
      final v = s.trim().replaceAll(RegExp(r'[^a-zA-Z0-9._-]+'), '_');
      return v.isEmpty ? 'unknown' : v;
    }

    final user = safe(config.username);
    final domain = safe(config.domain);
    return 'fedi3-backup-$user@$domain.json';
  }
}

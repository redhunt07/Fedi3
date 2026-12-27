/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:io';
import 'dart:math';

import 'package:cryptography/cryptography.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';

import 'package:flutter/foundation.dart';

import 'device_key.dart';

/// M-25/AS-01..04: how the configuration file was found on disk.
enum ConfigLoadStatus {
  /// JSON is intact but credentials cannot be read from the system vault.
  credentialsUnavailable,

  /// No config file and no backup: genuine first run.
  absent,

  /// Config file parsed successfully.
  ok,

  /// Config file was corrupt/missing but a valid `.bak` was recovered.
  recoveredFromBackup,

  /// Config file exists but is unreadable/unparsable and no backup helped.
  corrupt,
}

class ConfigLoadResult {
  const ConfigLoadResult({required this.status, this.data, this.error});

  final ConfigLoadStatus status;
  final Map<String, dynamic>? data;
  final String? error;

  bool get isOk =>
      status == ConfigLoadStatus.ok ||
      status == ConfigLoadStatus.recoveredFromBackup;
  bool get isUnavailable => status == ConfigLoadStatus.credentialsUnavailable;
  bool get isCorrupt => status == ConfigLoadStatus.corrupt;
  bool get isAbsent => status == ConfigLoadStatus.absent;
}

class ConfigStore {
  ConfigStore._();

  static Directory? _dirOverride;

  /// Mobile platforms expose no HOME directory, so the runner points the store
  /// at the app support directory, the only writable location there.
  static Directory? _baseDirectory;

  /// Tests point the store at a temp directory.
  @visibleForTesting
  static void useDirectoryForTesting(Directory? dir) {
    _dirOverride = dir;
  }

  /// Production override for platforms without a usable home directory.
  static void useBaseDirectory(Directory? dir) {
    _baseDirectory = dir;
  }

  static const _iosOptions = IOSOptions(
    accessibility: KeychainAccessibility.first_unlock_this_device,
  );

  /// Android keeps Fedi3 secrets in their own namespace. The default
  /// namespace shares one SharedPreferences file with the deprecated
  /// EncryptedSharedPreferences format of plugin 9.x: an interrupted or failed
  /// migration left both formats in the same file and every later read failed
  /// with `Could not decrypt key`. A dedicated namespace never holds old data.
  static const androidVaultNamespace = 'fedi3_vault_v2';
  static const _vault = FlutterSecureStorage(
    aOptions: AndroidOptions(storageNamespace: androidVaultNamespace),
    iOptions: _iosOptions,
  );

  /// Storage written by clients up to 0.12.9; read once to migrate.
  static const _legacyVault = FlutterSecureStorage(iOptions: _iosOptions);
  static const _secretFields = [
    'relayToken',
    'internalToken',
    'previousRelayToken',
    'backupRelayToken',
    'webrtcIceCredential',
    'webrtcIceUsername',
    'identityPrivateKeyPem',
    'chatIdentityPublicB64',
    'chatIdentitySecretB64',
  ];
  static final Map<String, String> _testVault = {};
  static final Map<String, String> _testLegacyVault = {};
  static bool _testVaultBroken = false;

  /// Tests simulate the pre-namespace store and a broken keystore.
  @visibleForTesting
  static Map<String, String> get legacyVaultForTesting => _testLegacyVault;
  @visibleForTesting
  static Map<String, String> get vaultForTesting => _testVault;
  @visibleForTesting
  static set vaultBrokenForTesting(bool value) => _testVaultBroken = value;
  @visibleForTesting
  static bool? androidOverrideForTesting;
  static bool get _android => androidOverrideForTesting ?? Platform.isAndroid;

  static Future<String?> _vaultRead(String key) async {
    if (_dirOverride == null) return _vault.read(key: key);
    if (_testVaultBroken) {
      throw StateError('Could not decrypt key. (test)');
    }
    return _testVault[key];
  }

  static Future<void> _vaultWrite(String key, String value) async {
    if (_dirOverride == null) return _vault.write(key: key, value: value);
    if (_testVaultBroken) {
      throw StateError('Could not decrypt key. (test)');
    }
    _testVault[key] = value;
  }

  /// Reads and writes single entries of the system credential store for
  /// secrets that live outside the configuration (see `DeviceKey`).
  static Future<String?> readVaultEntry(String key) => _vaultRead(key);
  static Future<void> writeVaultEntry(String key, String value) =>
      _vaultWrite(key, value);

  static Future<void> deleteVaultEntry(String key) => _vaultDelete(key);

  /// Android keeps a clear copy of the configuration for its headless engine,
  /// so secrets that must never be written in the clear skip that platform.
  static bool get runsOnAndroid => _android;

  static Future<void> _vaultDelete(String key) async {
    try {
      if (_dirOverride == null) {
        await _vault.delete(key: key);
      } else if (!_testVaultBroken) {
        _testVault.remove(key);
      }
    } catch (_) {
      // An orphaned entry only wastes space; it never blocks the profile.
    }
  }

  static Future<String?> _legacyRead(String key) async {
    if (!_android) return null;
    try {
      return _dirOverride == null
          ? await _legacyVault.read(key: key)
          : _testLegacyVault[key];
    } catch (_) {
      return null;
    }
  }

  /// Reads a sealed secret. Returns the value and whether it still lives in
  /// the pre-namespace Android store (so the caller reseals it).
  static Future<(String?, bool)> _readSecretWithSource(String key) async {
    Object? failure;
    try {
      final value = await _vaultRead(key);
      if (value != null) return (value, false);
    } catch (error) {
      failure = error;
    }
    final legacy = await _legacyRead(key);
    if (legacy != null) return (legacy, true);
    if (failure != null) throw failure;
    return (null, false);
  }

  static Future<Map<String, dynamic>> _seal(Map<String, dynamic> cfg) async {
    final public = Map<String, dynamic>.of(cfg);
    final secrets = <String, dynamic>{};
    for (final name in _secretFields) {
      if (public.containsKey(name)) secrets[name] = public.remove(name);
    }
    final key =
        'fedi3.config.${base64UrlEncode(List<int>.generate(24, (_) => Random.secure().nextInt(256)))}';
    final value = jsonEncode(secrets);
    await _vaultWrite(key, value);
    if (await _vaultRead(key) != value) {
      throw StateError('Secure storage verification failed');
    }
    public['_secretRef'] = key;
    return public;
  }

  static Future<(Map<String, dynamic>, bool)> _open(
    Map<String, dynamic> cfg,
  ) async {
    final ref = cfg['_secretRef'];
    if (ref == null) return (cfg, true);
    final (raw, legacy) = await _readSecretWithSource(ref.toString());
    if (raw == null) {
      throw StateError('Unlock the system keyring to load Fedi3 credentials');
    }
    final public = Map<String, dynamic>.of(cfg)..remove('_secretRef');
    public.addAll((jsonDecode(raw) as Map).cast<String, dynamic>());
    return (public, legacy);
  }

  /// Migrate only after verified keyring writes. Never fall back to plaintext.
  static Future<ConfigLoadResult> loadSecure() async {
    final result = load();
    if (result.data == null) return result;
    try {
      final (opened, needsReseal) = await _open(result.data!);
      if (needsReseal) {
        // Plaintext legacy config, or secrets still in the pre-namespace
        // Android store: move them into the current vault.
        await writeSecure(opened);
      } else {
        await _migrateBackup();
      }
      await writeBackgroundCache(opened);
      return ConfigLoadResult(status: result.status, data: opened);
    } catch (_) {
      // The headless Android service runs a second Flutter engine and can lose
      // access to the Keystore while the UI engine owns it, and a corrupted
      // keystore entry fails with `Could not decrypt key`. The app-private
      // cache keeps the profile alive without touching the keyring.
      final cached = await readBackgroundCache();
      if (cached != null) {
        // Self-heal: reseal the cached secrets into a fresh vault entry so the
        // next start no longer depends on the cache. Failure keeps the cache.
        try {
          await writeSecure(cached);
        } catch (_) {}
        return ConfigLoadResult(status: result.status, data: cached);
      }
      return const ConfigLoadResult(
        status: ConfigLoadStatus.credentialsUnavailable,
        error:
            'System credential storage unavailable. Unlock your keyring and restart Fedi3. Existing configuration was preserved.',
      );
    }
  }

  static Future<void> _migrateBackup() async {
    final previous = _readJsonFile(backupFile());
    if (previous == null || previous.containsKey('_secretRef')) return;
    final sealed = await _seal(previous);
    final tmp = File('${backupFile().path}.tmp');
    tmp.writeAsStringSync(jsonEncode(sealed), flush: true);
    _restrictFile(tmp);
    tmp.renameSync(backupFile().path);
  }

  static Future<void> writeSecure(Map<String, dynamic> cfg) async {
    // Each write seals a fresh entry. Entries referenced by neither the new
    // config nor its backup are deleted afterwards, so the vault stays at
    // two entries instead of growing with every settings change.
    final before = {
      _readJsonFile(configFile())?['_secretRef'],
      _readJsonFile(backupFile())?['_secretRef'],
    }.whereType<String>().toSet();
    final sealed = await _seal(cfg);
    // Seal legacy backup before the normal atomic write could copy plaintext.
    final previous = _readJsonFile(configFile());
    if (previous != null && !previous.containsKey('_secretRef')) {
      final oldSealed = await _seal(previous);
      _writeAtomically(oldSealed, keepBackup: false);
    }
    await _migrateBackup();
    _writeAtomically(sealed, keepBackup: true);
    await writeBackgroundCache(cfg);
    final live = {
      _readJsonFile(configFile())?['_secretRef'],
      _readJsonFile(backupFile())?['_secretRef'],
    };
    for (final ref in before.difference(live)) {
      await _vaultDelete(ref);
    }
  }

  /// Another private file of the app, next to the configuration.
  static File siblingFile(String name) => File(_join(_configDir().path, name));

  /// Replaces [target] in one step, readable only by the user.
  static void writePrivateFile(File target, String content) {
    target.parent.createSync(recursive: true);
    final tmp = File('${target.path}.tmp');
    tmp.writeAsStringSync(content, flush: true);
    _restrictFile(tmp);
    tmp.renameSync(target.path);
  }

  /// App-private copy of the configuration for the Android keep-alive
  /// engine, where the credential-store plugin can be unavailable. It is
  /// encrypted with the device key, which both engines reach through their
  /// own channel. Only a phone that could not create a device key keeps it in
  /// the clear, protected by the app sandbox as before.
  static File backgroundCacheFile() =>
      File(_join(_configDir().path, 'background_config.json'));

  static Future<void> writeBackgroundCache(Map<String, dynamic> cfg) async {
    try {
      final target = backgroundCacheFile();
      if (!_android) {
        // Older clients also wrote this Android-only cache on desktop. Remove
        // it only after the caller has successfully opened/written the vault.
        for (final file in [target, File('${target.path}.tmp')]) {
          if (file.existsSync()) file.deleteSync();
        }
        return;
      }
      // A locked device key throws: the copy on disk is kept as it is rather
      // than replaced by a clear one.
      final key = await DeviceKey.forCoreStart();
      var content = jsonEncode(cfg);
      if (key != null) {
        final box = await _cacheCipher.encrypt(
          utf8.encode(content),
          secretKey: SecretKey(base64Decode(key)),
        );
        content = jsonEncode({
          _cacheSealed: 1,
          'nonce': base64Encode(box.nonce),
          'box': base64Encode(box.cipherText),
          'mac': base64Encode(box.mac.bytes),
        });
      }
      writePrivateFile(target, content);
      _restrictFile(target);
    } catch (_) {
      // Notifications degrade to the keyring path when the cache is unwritable.
    }
  }

  static final _cacheCipher = AesGcm.with256bits();
  static const _cacheSealed = '_sealedWithDeviceKey';

  /// The cached configuration, or null when there is none or it cannot be
  /// opened. Copies written in the clear by older clients are still read.
  static Future<Map<String, dynamic>?> readBackgroundCache() async {
    if (!_android) return null;
    final stored = _readJsonFile(backgroundCacheFile());
    if (stored == null || !stored.containsKey(_cacheSealed)) return stored;
    try {
      final key = await DeviceKey.forCoreStart();
      if (key == null) return null;
      final clear = await _cacheCipher.decrypt(
        SecretBox(
          base64Decode(stored['box'] as String),
          nonce: base64Decode(stored['nonce'] as String),
          mac: Mac(base64Decode(stored['mac'] as String)),
        ),
        secretKey: SecretKey(base64Decode(key)),
      );
      final json = jsonDecode(utf8.decode(clear));
      return json is Map ? json.cast<String, dynamic>() : null;
    } catch (_) {
      return null;
    }
  }

  static File configFile() {
    final dir = _configDir();
    if (!dir.existsSync()) {
      dir.createSync(recursive: true);
      _restrictDirectory(dir);
    }
    return File(_join(dir.path, 'config.json'));
  }

  static File backupFile() => File('${configFile().path}.bak');
  static File _tempFile() => File('${configFile().path}.tmp');

  /// Reads the config and distinguishes "absent" from "corrupt" (AS-03).
  static ConfigLoadResult load() {
    final f = configFile();
    final bak = backupFile();

    if (f.existsSync()) {
      final parsed = _readJsonFile(f);
      if (parsed != null) {
        return ConfigLoadResult(status: ConfigLoadStatus.ok, data: parsed);
      }
    }

    if (bak.existsSync()) {
      final parsed = _readJsonFile(bak);
      if (parsed != null) {
        // Restore the main file from the last known good backup.
        try {
          _writeAtomically(parsed, keepBackup: false);
        } catch (_) {
          // Recovery still succeeds for this process even if the restore fails.
        }
        return ConfigLoadResult(
          status: ConfigLoadStatus.recoveredFromBackup,
          data: parsed,
        );
      }
    }

    if (!f.existsSync()) {
      return const ConfigLoadResult(status: ConfigLoadStatus.absent);
    }
    return const ConfigLoadResult(
      status: ConfigLoadStatus.corrupt,
      error: 'config.json is not valid JSON and no valid .bak exists',
    );
  }

  /// Backwards-compatible accessor: returns null for absent/corrupt.
  static Map<String, dynamic>? readConfig() => load().data;

  /// Writes the config atomically: temp file + flush + rename, keeping the
  /// previous content in `config.json.bak`, and restricting permissions to 600
  /// on POSIX (AS-01/AS-04).
  static void writeConfig(Map<String, dynamic> cfg) {
    _writeAtomically(cfg, keepBackup: true);
  }

  static void _writeAtomically(
    Map<String, dynamic> cfg, {
    required bool keepBackup,
  }) {
    final target = configFile();
    final tmp = _tempFile();
    final encoded = const JsonEncoder.withIndent('  ').convert(cfg);

    if (keepBackup && target.existsSync()) {
      final previous = _readJsonFile(target);
      if (previous != null) {
        final bakTmp = File('${backupFile().path}.tmp');
        bakTmp.writeAsStringSync(
          const JsonEncoder.withIndent('  ').convert(previous),
          flush: true,
        );
        _restrictFile(bakTmp);
        bakTmp.renameSync(backupFile().path);
        _restrictFile(backupFile());
      }
    }

    tmp.writeAsStringSync(encoded, flush: true);
    _restrictFile(tmp);
    tmp.renameSync(target.path);
    _restrictFile(target);
  }

  static void clear() {
    final f = configFile();
    if (f.existsSync()) {
      f.deleteSync();
    }
    final tmp = _tempFile();
    if (tmp.existsSync()) {
      tmp.deleteSync();
    }
    final bak = backupFile();
    if (bak.existsSync()) {
      bak.deleteSync();
    }
    final cache = backgroundCacheFile();
    if (cache.existsSync()) {
      cache.deleteSync();
    }
  }

  static Map<String, dynamic>? _readJsonFile(File f) {
    try {
      final text = f.readAsStringSync();
      if (text.trim().isEmpty) return null;
      final json = jsonDecode(text);
      if (json is! Map) return null;
      return json.cast<String, dynamic>();
    } catch (_) {
      return null;
    }
  }

  static void _restrictFile(File f) {
    if (Platform.isWindows) return;
    try {
      Process.runSync('chmod', ['600', f.path]);
    } catch (_) {
      // Permissions are best-effort; the atomic write already protects data.
    }
  }

  static void _restrictDirectory(Directory d) {
    if (Platform.isWindows) return;
    try {
      Process.runSync('chmod', ['700', d.path]);
    } catch (_) {}
  }

  static Directory _configDir() {
    if (_dirOverride != null) return _dirOverride!;
    if (_baseDirectory != null) return _baseDirectory!;
    if (Platform.isWindows) {
      final base = Platform.environment['APPDATA'] ??
          Platform.environment['USERPROFILE'] ??
          '.';
      return Directory(_join(base, 'Fedi3'));
    }
    if (Platform.isMacOS) {
      final home = Platform.environment['HOME'] ?? '.';
      return Directory(_join(home, 'Library', 'Application Support', 'Fedi3'));
    }
    final xdg = Platform.environment['XDG_CONFIG_HOME'];
    if (xdg != null && xdg.trim().isNotEmpty) {
      return Directory(_join(xdg, 'fedi3'));
    }
    final home = Platform.environment['HOME'] ?? '.';
    return Directory(_join(home, '.config', 'fedi3'));
  }

  static String _join(String a, [String? b, String? c, String? d]) {
    final parts = [
      a,
      b,
      c,
      d,
    ].whereType<String>().where((p) => p.isNotEmpty).toList();
    final sep = Platform.pathSeparator;
    return parts.join(sep);
  }
}

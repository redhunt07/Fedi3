import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:fedi3/services/backup_codec.dart';
import 'package:fedi3/model/ui_prefs.dart';
import 'package:fedi3/state/config_store.dart';

import '../support/test_config.dart';

void main() {
  test(
    'encrypted settings authenticate data and preserve legacy imports',
    () async {
      final config = buildTestConfig();
      final prefs = UiPrefs.defaults();
      final raw = await BackupCodec.encodeEncrypted(
        config: config,
        prefs: prefs,
        passphrase: 'a long private passphrase',
      );
      expect(raw, isNot(contains(config.relayToken)));
      expect(
        (await BackupCodec.decodeEncrypted(
          raw,
          passphrase: 'a long private passphrase',
        ))
            .config
            .relayToken,
        config.relayToken,
      );
      await expectLater(
        BackupCodec.decodeEncrypted(
          raw,
          passphrase: 'a wrong private passphrase',
        ),
        throwsFormatException,
      );
      final changed = jsonDecode(raw) as Map<String, dynamic>;
      final ciphertext = base64Decode(changed['ciphertext'] as String);
      ciphertext[0] ^= 1;
      changed['ciphertext'] = base64Encode(ciphertext);
      await expectLater(
        BackupCodec.decodeEncrypted(
          jsonEncode(changed),
          passphrase: 'a long private passphrase',
        ),
        throwsFormatException,
      );
      final legacy = BackupCodec.encode(config: config, prefs: prefs);
      expect(
        (await BackupCodec.decodeEncrypted(
          legacy,
          passphrase: '',
        ))
            .config
            .username,
        config.username,
      );
    },
  );

  test('legacy config and backup migrate without secrets on disk', () async {
    final dir = await Directory.systemTemp.createTemp('fedi3-keyring-test');
    ConfigStore.useDirectoryForTesting(dir);
    try {
      final config = buildTestConfig().toJson();
      // Simulate the plaintext cache left by a previous desktop client.
      ConfigStore.backgroundCacheFile().writeAsStringSync(jsonEncode(config));
      File('${ConfigStore.backgroundCacheFile().path}.tmp')
          .writeAsStringSync(jsonEncode(config));
      ConfigStore.writeConfig(config);
      ConfigStore.writeConfig({...config, 'username': 'bob'});
      final result = await ConfigStore.loadSecure();
      expect(result.data!['relayToken'], config['relayToken']);
      expect(ConfigStore.backgroundCacheFile().existsSync(), isFalse);
      expect(
        File('${ConfigStore.backgroundCacheFile().path}.tmp').existsSync(),
        isFalse,
      );
      for (final file in [ConfigStore.configFile(), ConfigStore.backupFile()]) {
        expect(
          file.readAsStringSync(),
          isNot(contains(config['relayToken'] as String)),
        );
        expect(jsonDecode(file.readAsStringSync()), contains('_secretRef'));
      }
      ConfigStore.configFile().writeAsStringSync('{broken');
      final recovered = await ConfigStore.loadSecure();
      expect(recovered.status, ConfigLoadStatus.recoveredFromBackup);
      expect(recovered.data!['internalToken'], config['internalToken']);
    } finally {
      ConfigStore.useDirectoryForTesting(null);
      await dir.delete(recursive: true);
    }
  });
  test(
    'missing keyring record preserves config and prevents autostart',
    () async {
      final dir = await Directory.systemTemp.createTemp('fedi3-locked-keyring');
      ConfigStore.useDirectoryForTesting(dir);
      try {
        const raw =
            '{"username":"alice","_secretRef":"fedi3.config.unavailable"}';
        ConfigStore.configFile().writeAsStringSync(raw);
        // A stale Android cache must never bypass a locked desktop keyring.
        final cached = jsonEncode(buildTestConfig().toJson());
        ConfigStore.backgroundCacheFile().writeAsStringSync(cached);
        final result = await ConfigStore.loadSecure();
        expect(result.isUnavailable, isTrue);
        expect(result.isCorrupt, isFalse);
        expect(result.data, isNull);
        expect(ConfigStore.configFile().readAsStringSync(), raw);
        // Keep the legacy file recoverable until the vault is available again.
        expect(ConfigStore.backgroundCacheFile().readAsStringSync(), cached);
      } finally {
        ConfigStore.useDirectoryForTesting(null);
        await dir.delete(recursive: true);
      }
    },
  );

  group('Android vault namespace', () {
    late Directory dir;
    setUp(() async {
      dir = await Directory.systemTemp.createTemp('fedi3-android-vault');
      ConfigStore.useDirectoryForTesting(dir);
      ConfigStore.androidOverrideForTesting = true;
      ConfigStore.vaultForTesting.clear();
      ConfigStore.legacyVaultForTesting.clear();
    });
    tearDown(() async {
      ConfigStore.vaultBrokenForTesting = false;
      ConfigStore.androidOverrideForTesting = null;
      ConfigStore.vaultForTesting.clear();
      ConfigStore.legacyVaultForTesting.clear();
      ConfigStore.useDirectoryForTesting(null);
      await dir.delete(recursive: true);
    });

    test('secrets in the pre-namespace store move to the new vault', () async {
      final config = buildTestConfig().toJson();
      const ref = 'fedi3.config.legacy';
      ConfigStore.legacyVaultForTesting[ref] = jsonEncode({
        'relayToken': config['relayToken'],
        'internalToken': config['internalToken'],
      });
      final public = Map<String, dynamic>.of(config)
        ..remove('relayToken')
        ..remove('internalToken')
        ..['_secretRef'] = ref;
      ConfigStore.writeConfig(public);
      final result = await ConfigStore.loadSecure();
      expect(result.isOk, isTrue);
      expect(result.data!['relayToken'], config['relayToken']);
      final newRef =
          jsonDecode(ConfigStore.configFile().readAsStringSync())['_secretRef']
              as String;
      expect(newRef, isNot(ref));
      expect(ConfigStore.vaultForTesting, contains(newRef));
    });

    test('a broken keystore falls back to the cache and heals', () async {
      final config = buildTestConfig().toJson();
      await ConfigStore.writeSecure(config);
      ConfigStore.vaultBrokenForTesting = true;
      final broken = await ConfigStore.loadSecure();
      expect(broken.isOk, isTrue);
      expect(broken.data!['relayToken'], config['relayToken']);
      ConfigStore.vaultBrokenForTesting = false;
      ConfigStore.vaultForTesting.clear();
      // Next start: the vault lost its entries, the cache still heals it.
      final healed = await ConfigStore.loadSecure();
      expect(healed.data!['relayToken'], config['relayToken']);
      final third = await ConfigStore.loadSecure();
      expect(third.data!['relayToken'], config['relayToken']);
      expect(ConfigStore.vaultForTesting, isNotEmpty);
    });

    test('repeated saves do not grow the vault', () async {
      final config = buildTestConfig().toJson();
      for (var i = 0; i < 6; i++) {
        await ConfigStore.writeSecure({...config, 'username': 'user$i'});
      }
      expect(ConfigStore.vaultForTesting.length, lessThanOrEqualTo(2));
      final result = await ConfigStore.loadSecure();
      expect(result.data!['username'], 'user5');
    });
  });
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:io';

import 'package:fedi3/state/config_store.dart';
import 'package:fedi3/state/device_key.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  late Directory dir;

  setUp(() {
    dir = Directory.systemTemp.createTempSync('fedi3-device-key');
    ConfigStore.useDirectoryForTesting(dir);
    ConfigStore.vaultForTesting.clear();
    ConfigStore.vaultBrokenForTesting = false;
    ConfigStore.androidOverrideForTesting = false;
  });

  tearDown(() {
    ConfigStore.vaultBrokenForTesting = false;
    ConfigStore.androidOverrideForTesting = null;
    ConfigStore.vaultForTesting.clear();
    ConfigStore.useDirectoryForTesting(null);
    dir.deleteSync(recursive: true);
  });

  test('creates a 32-byte key once and keeps returning it', () async {
    final first = await DeviceKey.forCoreStart();
    expect(base64Decode(first!), hasLength(32));
    expect(ConfigStore.vaultForTesting[DeviceKey.vaultEntry], first);
    expect(DeviceKey.markerFile().existsSync(), isTrue);
    expect(DeviceKey.markerFile().readAsStringSync(), isNot(contains(first)));
    expect(await DeviceKey.forCoreStart(), first);
  });

  test('a credential store that lost the key is reported, not replaced',
      () async {
    await DeviceKey.forCoreStart();
    ConfigStore.vaultForTesting.clear();
    await expectLater(
        DeviceKey.forCoreStart(), throwsA(isA<DeviceKeyUnavailable>()));
    expect(ConfigStore.vaultForTesting, isEmpty);
  });

  test('a locked credential store is reported once a key exists', () async {
    final key = await DeviceKey.forCoreStart();
    ConfigStore.vaultBrokenForTesting = true;
    await expectLater(
        DeviceKey.forCoreStart(), throwsA(isA<DeviceKeyUnavailable>()));
    ConfigStore.vaultBrokenForTesting = false;
    expect(await DeviceKey.forCoreStart(), key);
  });

  test('another key in the credential store is refused', () async {
    await DeviceKey.forCoreStart();
    ConfigStore.vaultForTesting[DeviceKey.vaultEntry] =
        base64Encode(List.filled(32, 1));
    await expectLater(
        DeviceKey.forCoreStart(), throwsA(isA<DeviceKeyUnavailable>()));
  });

  test('a lost marker is rebuilt from the surviving key', () async {
    final key = await DeviceKey.forCoreStart();
    DeviceKey.markerFile().deleteSync();
    expect(await DeviceKey.forCoreStart(), key);
    expect(DeviceKey.markerFile().existsSync(), isTrue);
  });

  test('without a working credential store keys stay as before', () async {
    ConfigStore.vaultBrokenForTesting = true;
    expect(await DeviceKey.forCoreStart(), isNull);
    expect(DeviceKey.markerFile().existsSync(), isFalse);
  });

  group('Android', () {
    setUp(() => ConfigStore.androidOverrideForTesting = true);
    tearDown(() => DeviceKey.androidKeyForTesting = null);

    test('the key comes from the Keystore channel, not the plugin', () async {
      final key = base64Encode(List.filled(32, 7));
      DeviceKey.androidKeyForTesting = () async => key;
      expect(await DeviceKey.forCoreStart(), key);
      expect(ConfigStore.vaultForTesting, isEmpty);
      expect(DeviceKey.markerFile().existsSync(), isFalse);
    });

    test('the background copy of the configuration is encrypted', () async {
      final key = base64Encode(List.filled(32, 7));
      DeviceKey.androidKeyForTesting = () async => key;
      final config = {'username': 'alice', 'relayToken': 'secret-token-value'};
      await ConfigStore.writeBackgroundCache(config);
      final onDisk = ConfigStore.backgroundCacheFile().readAsStringSync();
      expect(onDisk, isNot(contains('secret-token-value')));
      expect(onDisk, isNot(contains('alice')));
      expect(await ConfigStore.readBackgroundCache(), config);

      // Another key, or none, does not open it and does not destroy it.
      DeviceKey.androidKeyForTesting =
          () async => base64Encode(List.filled(32, 8));
      expect(await ConfigStore.readBackgroundCache(), isNull);
      DeviceKey.androidKeyForTesting = () async => null;
      expect(await ConfigStore.readBackgroundCache(), isNull);
      expect(ConfigStore.backgroundCacheFile().readAsStringSync(), onDisk);
    });

    test('a locked Keystore keeps the copy on disk untouched', () async {
      final key = base64Encode(List.filled(32, 7));
      DeviceKey.androidKeyForTesting = () async => key;
      await ConfigStore.writeBackgroundCache({'username': 'alice'});
      final onDisk = ConfigStore.backgroundCacheFile().readAsStringSync();
      DeviceKey.androidKeyForTesting =
          () async => throw const DeviceKeyUnavailable('test');
      await ConfigStore.writeBackgroundCache({'username': 'bob'});
      expect(ConfigStore.backgroundCacheFile().readAsStringSync(), onDisk);
    });

    test('a clear copy of an older client is read and then replaced', () async {
      ConfigStore.backgroundCacheFile()
          .writeAsStringSync(jsonEncode({'username': 'alice'}));
      DeviceKey.androidKeyForTesting =
          () async => base64Encode(List.filled(32, 7));
      final old = await ConfigStore.readBackgroundCache();
      expect(old, {'username': 'alice'});
      await ConfigStore.writeBackgroundCache(old!);
      expect(ConfigStore.backgroundCacheFile().readAsStringSync(),
          isNot(contains('alice')));
    });

    test('a phone without a device key keeps the clear copy', () async {
      DeviceKey.androidKeyForTesting = () async => null;
      await ConfigStore.writeBackgroundCache({'username': 'alice'});
      expect(await ConfigStore.readBackgroundCache(), {'username': 'alice'});
    });
  });
}

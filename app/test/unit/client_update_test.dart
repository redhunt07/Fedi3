/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart';
import 'package:cryptography/cryptography.dart' show Ed25519, SimpleKeyPair;
import 'package:fedi3/services/client_update_service.dart';
import 'package:fedi3/services/release_keys.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_http.dart';

const _name = 'Fedi3-linux-x86_64.AppImage';
const _base = 'https://github.com/redhunt07/Fedi3';
const _tag = 'v0.10.1';
final _bytes = utf8.encode('verified AppImage content');
final _digest = sha256.convert(_bytes).toString();

Map<String, dynamic> _asset(String name, int size, {String? digest}) => {
      'name': name,
      'size': size,
      'state': 'uploaded',
      'browser_download_url': '$_base/releases/download/$_tag/$name',
      if (digest != null) 'digest': 'sha256:$digest',
    };

Map<String, dynamic> _release({bool digest = true, bool signature = true}) => {
      'draft': false,
      'prerelease': false,
      'tag_name': _tag,
      'html_url': '$_base/releases/tag/$_tag',
      'body': 'Release notes',
      'assets': [
        _asset(_name, _bytes.length, digest: digest ? _digest : null),
        _asset('checksums.txt', 100),
        if (signature) _asset('checksums.txt.sig', 89),
      ],
    };

void main() {
  late FakeHttpClient client;
  late ClientUpdateService service;
  late Directory temp;
  late SimpleKeyPair key;

  Future<void> publish(String checksums,
      {String version = _tag, SimpleKeyPair? by, String? signature}) async {
    final signed = await Ed25519().sign(
        utf8.encode('fedi3-release $version\n$checksums'),
        keyPair: by ?? key);
    client.route(
        'GET',
        '/redhunt07/Fedi3/releases/download/$_tag/checksums.txt',
        FakeHttpResponse(body: checksums));
    client.route(
        'GET',
        '/redhunt07/Fedi3/releases/download/$_tag/checksums.txt.sig',
        FakeHttpResponse(body: signature ?? '${base64Encode(signed.bytes)}\n'));
  }

  setUp(() async {
    client = FakeHttpClient();
    key = await Ed25519().newKeyPair();
    final backup = await (await Ed25519().newKeyPair()).extractPublicKey();
    final main = await key.extractPublicKey();
    service = ClientUpdateService(
        client: client,
        keys: [base64Encode(backup.bytes), base64Encode(main.bytes)]);
    await publish('$_digest  $_name\n');
    temp = Directory.systemTemp.createTempSync('fedi3-updater-test-');
    client.json('GET', '/repos/redhunt07/Fedi3/releases/latest', _release());
    client.route('GET', '/redhunt07/Fedi3/releases/download/$_tag/$_name',
        FakeHttpResponse(body: utf8.decode(_bytes)));
  });
  tearDown(() => temp.deleteSync(recursive: true));

  Future<ClientUpdate?> check(
          {String current = '0.10.0', String arch = 'x64'}) =>
      service.check(currentVersion: current, os: 'linux', architecture: arch);

  test('compares numeric versions and never offers a downgrade', () async {
    expect((await check(current: '0.9.19'))!.available, isTrue);
    expect((await check(current: '0.10.1'))!.available, isFalse);
    expect((await check(current: '0.11.0'))!.available, isFalse);
    expect((await check())!.asset!.name, _name);
    expect(client.requests.every((r) => r.method == 'GET'), isTrue);
    for (final request in client.requests) {
      expect(request.headers.keys.map((k) => k.toLowerCase()),
          isNot(contains('authorization')));
      expect(request.headers.keys.map((k) => k.toLowerCase()),
          isNot(contains('x-fedi3-internal')));
    }
  });

  test('unsupported architectures get release information without x64 packages',
      () async {
    expect((await check(arch: 'arm64'))!.asset, isNull);
    expect(ClientUpdateService.assetName('windows', 'x64'),
        'Fedi3-windows-x64.zip');
    expect(ClientUpdateService.assetName('android', 'arm64'), isNull);
  });

  test('no published release is a valid empty result', () async {
    client.route('GET', '/repos/redhunt07/Fedi3/releases/latest',
        FakeHttpResponse(statusCode: 404));
    expect(await check(), isNull);
  });

  test('server and invalid JSON errors remain visible to manual checks',
      () async {
    client.route('GET', '/repos/redhunt07/Fedi3/releases/latest',
        FakeHttpResponse(statusCode: 429));
    await expectLater(check(), throwsA(isA<ClientUpdateException>()));
    client.route('GET', '/repos/redhunt07/Fedi3/releases/latest',
        FakeHttpResponse(body: 'not json'));
    await expectLater(check(), throwsFormatException);
  });

  for (final field in ['draft', 'prerelease']) {
    test('rejects $field releases', () async {
      client.json('GET', '/repos/redhunt07/Fedi3/releases/latest',
          _release()..[field] = true);
      await expectLater(check(), throwsA(isA<ClientUpdateException>()));
    });
  }

  test('rejects asset URLs outside the official tagged release', () async {
    final raw = _release();
    (raw['assets'] as List).first['browser_download_url'] =
        'https://evil.test/update';
    client.json('GET', '/repos/redhunt07/Fedi3/releases/latest', raw);
    await expectLater(check(), throwsA(isA<ClientUpdateException>()));
  });

  test('rejects release page spoofing, duplicate packages and unbounded sizes',
      () async {
    for (final raw in [
      _release()..['html_url'] = 'https://evil.test',
      _release()..['assets'] = [_asset(_name, 2), _asset(_name, 2)],
      _release()
        ..['assets'] = [_asset(_name, ClientUpdateService.maxPackageBytes + 1)],
    ]) {
      client.json('GET', '/repos/redhunt07/Fedi3/releases/latest', raw);
      await expectLater(check(), throwsA(isA<ClientUpdateException>()));
    }
  });

  test('download verifies digest and keeps only the completed package',
      () async {
    var received = 0;
    final package = await service.download((await check())!, temp,
        onProgress: (value, total) {
      received = value;
      expect(total, _bytes.length);
    });
    expect(received, _bytes.length);
    expect(await package.file.readAsBytes(), _bytes);
    expect(package.sha256, _digest);
    expect(package.file.path.endsWith('.part'), isFalse);
  });

  test('refuses a release that no key of the app signed for this version',
      () async {
    final update = (await check())!;
    final checksums = '$_digest  $_name\n';
    final stranger = await Ed25519().newKeyPair();
    for (final attempt in [
      () => publish(checksums, by: stranger),
      () => publish(checksums, version: 'v0.10.0'),
      () => publish(checksums, signature: 'not a signature'),
      () => publish(checksums, signature: ''),
    ]) {
      await attempt();
      await expectLater(service.download(update, temp),
          throwsA(isA<ClientUpdateException>()));
    }
    client.json('GET', '/repos/redhunt07/Fedi3/releases/latest',
        _release(signature: false));
    await expectLater(service.download((await check())!, temp),
        throwsA(isA<ClientUpdateException>()));
    expect(
        client.requestsFor(
            'GET', '/redhunt07/Fedi3/releases/download/$_tag/$_name'),
        isEmpty);
    expect(temp.listSync(), isEmpty);
  });

  test('refuses a package whose published digest is not the signed one',
      () async {
    await publish('${'0' * 64}  $_name\n');
    await expectLater(service.download((await check())!, temp),
        throwsA(isA<ClientUpdateException>()));
  });

  test('the app carries two different release keys', () {
    expect(releaseKeys.toSet(), hasLength(2));
    for (final key in releaseKeys) {
      expect(base64Decode(key), hasLength(32));
    }
  });

  test('refuses missing or ambiguous checksums before downloading a package',
      () async {
    client.json('GET', '/repos/redhunt07/Fedi3/releases/latest',
        _release(digest: false));
    final update = (await check())!;
    for (final body in ['invalid', '$_digest  $_name\n$_digest  $_name\n']) {
      await publish(body);
      await expectLater(service.download(update, temp),
          throwsA(isA<ClientUpdateException>()));
    }
    expect(
        client.requestsFor(
            'GET', '/redhunt07/Fedi3/releases/download/$_tag/$_name'),
        isEmpty);
  });

  test(
      'checksum failure removes temporary files and preserves the installed app',
      () async {
    final target = File('${temp.path}/installed.AppImage')
      ..writeAsStringSync('old version');
    client.json('GET', '/repos/redhunt07/Fedi3/releases/latest',
        _release(digest: false));
    await publish('${'0' * 64}  $_name\n');
    await expectLater(service.download((await check())!, temp),
        throwsA(isA<ClientUpdateException>()));
    expect(temp.listSync().map((f) => f.path), [target.path]);
    expect(target.readAsStringSync(), 'old version');
  });

  test('truncated downloads are rejected and cleaned up', () async {
    client.route('GET', '/redhunt07/Fedi3/releases/download/$_tag/$_name',
        FakeHttpResponse(body: 'short'));
    await expectLater(service.download((await check())!, temp),
        throwsA(isA<ClientUpdateException>()));
    expect(temp.listSync(), isEmpty);
  });

  test('installs AppImage with executable permissions and a previous copy',
      () async {
    final target = File('${temp.path}/installed.AppImage')
      ..writeAsStringSync('old version');
    final package = await service.download((await check())!, temp);
    await service.installAppImage(package, target.path);
    expect(await target.readAsBytes(), _bytes);
    expect(File('${target.path}.previous').readAsStringSync(), 'old version');
    expect((await target.stat()).mode & 0x49, 0x49);
  }, skip: !Platform.isLinux);

  test('rechecks staged package and leaves the current app intact on tampering',
      () async {
    final target = File('${temp.path}/installed.AppImage')
      ..writeAsStringSync('old version');
    final package = await service.download((await check())!, temp);
    await package.file.writeAsString('tampered');
    await expectLater(service.installAppImage(package, target.path),
        throwsA(isA<ClientUpdateException>()));
    expect(target.readAsStringSync(), 'old version');
    expect(File('${target.path}.previous').existsSync(), isFalse);
  }, skip: !Platform.isLinux);
}

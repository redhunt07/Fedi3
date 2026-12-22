/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/services/instance_repository.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_http.dart';

const _schema = 'http://nodeinfo.diaspora.software/ns/schema';

void main() {
  late FakeHttpClient client;
  late Directory dir;

  setUp(() {
    client = FakeHttpClient();
    CoreHttp.useTestClient(client);
    dir = Directory.systemTemp.createTempSync('fedi3_instances_');
    InstanceRepository.useDirectoryForTesting(dir);
  });
  tearDown(() {
    CoreHttp.reset();
    InstanceRepository.useDirectoryForTesting(null);
    dir.deleteSync(recursive: true);
  });

  void serve(String href, Object nodeInfo, {String path = '/nodeinfo/2.1'}) {
    client.json('GET', '/.well-known/nodeinfo', {
      'links': [
        {'rel': '$_schema/2.0', 'href': 'https://social.test/nodeinfo/2.0'},
        {'rel': '$_schema/2.1', 'href': href},
        {'rel': 'https://www.w3.org/ns/activitystreams#Application'},
      ],
    });
    client.json('GET', path, nodeInfo);
  }

  Future<InstanceInfo?> lookup([String user = 'a']) =>
      InstanceRepository.instance.lookup('https://social.test/users/$user');

  test('reads the newest schema once for all the accounts of a server',
      () async {
    serve('https://social.test/nodeinfo/2.1', {
      'software': {'name': 'Sharkey', 'version': '2025.4.1'},
      'metadata': {'nodeName': '  Blue\u202e\n Reef '},
    });
    final both = await Future.wait([lookup('a'), lookup('b')]);
    expect(both.first!.software, 'sharkey');
    expect(both.first!.version, '2025.4.1');
    expect(both.first!.name, 'Blue Reef');
    expect(both.first!.host, 'social.test');
    expect(both.last, same(both.first));
    expect(InstanceRepository.instance.peek('https://social.test/@c'),
        same(both.first));
    expect(client.requests, hasLength(2));
  });

  test('keeps the answer on disk', () async {
    serve('/nodeinfo/2.1', {
      'software': {'name': 'mastodon', 'version': '4.5.0'},
    });
    expect((await lookup())!.name, isEmpty);
    final file = File('${dir.path}/instances.json');
    for (var i = 0; i < 100 && !file.existsSync(); i++) {
      await Future<void>.delayed(const Duration(milliseconds: 10));
    }
    InstanceRepository.useDirectoryForTesting(dir);
    client.requests.clear();
    expect((await lookup())!.software, 'mastodon');
    expect(client.requests, isEmpty);
  });

  test('an old answer survives a server that is offline', () async {
    File('${dir.path}/instances.json').writeAsStringSync(
        '{"https://social.test":{"software":"pleroma","version":"","name":"",'
        '"at":0}}');
    client.sendError = const SocketException('offline');
    expect((await lookup())!.software, 'pleroma');
    expect(client.sendCount, 1);
  });

  test('a failed server is not asked again at every post', () async {
    expect(await lookup(), isNull);
    expect(await lookup(), isNull);
    expect(client.requests, hasLength(1));
  });

  test('ignores links to other servers and malformed answers', () async {
    serve('https://elsewhere.test/nodeinfo/2.1', {
      'software': {'name': 'mastodon'},
    });
    expect(await lookup(), isNull);
    expect(client.requests.map((r) => r.url.host), everyElement('social.test'));

    expect(InstanceInfo.fromNodeInfo('h', {'software': 'mastodon'}), isNull);
    expect(
        InstanceInfo.fromNodeInfo('h', {
          'software': {'name': '<b>x</b>'}
        }),
        isNull);
    expect(await InstanceRepository.instance.lookup('acct:a@b'), isNull);
  });
}

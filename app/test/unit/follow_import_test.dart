/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:fedi3/services/follow_import.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_core.dart';
import '../support/test_config.dart';

class FakeFollowApi implements FollowImportApi {
  final followed = <String>[];
  final alreadyFollowing = <String>{};
  final unreachable = <String>{};
  Completer<void>? gate;

  @override
  Future<String> resolve(String account) async {
    await gate?.future;
    if (unreachable.contains(account)) throw StateError('no such host');
    final parts = account.split('@');
    return 'https://${parts[1]}/users/${parts[0]}';
  }

  @override
  Future<String> status(String actorUrl) async =>
      alreadyFollowing.contains(actorUrl) ? 'accepted' : 'none';

  @override
  Future<void> follow(String actorUrl) async => followed.add(actorUrl);
}

Future<void> settled(FollowImport job) async {
  for (var i = 0; i < 200 && job.running; i++) {
    await Future<void>.delayed(const Duration(milliseconds: 5));
  }
}

void main() {
  group('list of follows', () {
    test('reads the file exported by Mastodon', () {
      const csv = 'Account address,Show boosts,Notify on new posts,Languages\n'
          'Gargron@mastodon.social,true,false,\n'
          'dansup@pixelfed.social,false,true,"en, it"\r\n'
          'gargron@mastodon.social,true,false,\n';
      expect(FollowList.parse(csv),
          ['gargron@mastodon.social', 'dansup@pixelfed.social']);
    });

    test('reads one address per line, with or without the first @', () {
      expect(
        FollowList.parse('@a@one.example\n  b@two.example  \n'
            'https://three.example/@c\nhttps://four.example/users/d\n'
            '"e@five.example"\nacct:f@six.example'),
        [
          'a@one.example',
          'b@two.example',
          'c@three.example',
          'd@four.example',
          'e@five.example',
          'f@six.example',
        ],
      );
    });

    test('skips what is not a public account address', () {
      const junk = 'hello\n'
          'user@localhost\n'
          'user@192.168.1.10\n'
          'user@[::1]\n'
          'user@host.example:8080\n'
          'user@host.example/path\n'
          'http://plain.example/@user\n'
          'a b@host.example\n'
          'user@@host.example\n'
          '@host.example\n';
      expect(FollowList.parse(junk), isEmpty);
    });

    test('stops at the largest list it accepts', () {
      final many = [
        for (var i = 0; i < FollowList.maxAccounts + 50; i++) 'u$i@big.example'
      ].join('\n');
      expect(FollowList.parse(many), hasLength(FollowList.maxAccounts));
    });
  });

  group('import', () {
    late FakeFollowApi api;
    late FollowImport job;

    setUp(() {
      api = FakeFollowApi();
      job = FollowImport(api: (_) => api, pause: Duration.zero);
    });

    test('follows who is new, and tells apart who was followed or unreachable',
        () async {
      final app = buildTestAppState(config: buildTestConfig());
      await app.startCore();
      api.alreadyFollowing.add('https://two.example/users/b');
      api.unreachable.add('c@gone.example');

      job.start(app, [
        'a@one.example',
        'b@two.example',
        'c@gone.example',
        // Nobody follows themselves.
        'alice@example.test',
      ]);
      await settled(job);

      expect(api.followed, ['https://one.example/users/a']);
      expect(job.total, 3);
      expect((job.followed, job.already), (1, 1));
      expect(job.failed, ['c@gone.example']);
      expect(job.finished, isTrue);

      api.unreachable.clear();
      job.retryFailed();
      await settled(job);
      expect(job.failed, isEmpty);
      expect(job.followed, 2);
      app.dispose();
    });

    test('pauses when the core stops and goes on from there', () async {
      final app = buildTestAppState(config: buildTestConfig());
      await app.startCore();
      api.gate = Completer<void>();
      job.start(app, ['a@one.example', 'b@two.example', 'c@three.example']);
      await app.stopCore();
      api.gate!.completeError(StateError('connection closed'));
      await settled(job);

      expect(job.running, isFalse);
      expect(job.failed, isEmpty);
      expect(job.remaining, 3);

      api.gate = null;
      await app.startCore();
      job.resume();
      await settled(job);
      expect(job.followed, 3);
      app.dispose();
    });

    test('never follows for another account than the one that asked', () async {
      final dir = Directory.systemTemp.createTempSync('fedi3_import_');
      useTempStores(dir);
      addTearDown(() {
        resetStoreOverrides();
        dir.deleteSync(recursive: true);
      });
      final core = FakeCoreRuntime();
      final app = buildTestAppState(config: buildTestConfig(), core: core);
      await app.startCore();
      api.gate = Completer<void>();
      job.start(app, ['a@one.example', 'b@two.example', 'c@three.example']);
      // Another account is opened in the meantime.
      await app.replaceConfig(
          buildTestConfig(username: 'bob', domain: 'other.test'));
      api.gate!.complete();
      await settled(job);

      expect(api.followed, isEmpty);
      expect(job.belongsTo(app.config), isFalse);
      job.resume();
      expect(job.running, isFalse);
      app.dispose();
    });
  });
}

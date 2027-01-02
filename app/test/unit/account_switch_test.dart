/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:io';

import 'package:fedi3/core/core_api.dart';
import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/ui_prefs.dart';
import 'package:fedi3/state/account_store.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/state/config_store.dart';
import 'package:fedi3/state/followed_feeds.dart';
import 'package:fedi3/state/news_store.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/test_config.dart';

void main() {
  late Directory dir;
  late FakeCoreRuntime core;

  File file(String name) => File('${dir.path}/$name');
  String? startedAs() => core.lastConfigJson == null
      ? null
      : (jsonDecode(core.lastConfigJson!) as Map)['username'] as String;

  Future<AppState> load() => AppState.load(core: core, watchdogEnabled: false);

  final alice = buildTestConfig();
  final bob = buildTestConfig(
    username: 'bob',
    domain: 'other.test',
    publicBaseUrl: 'https://other.test',
    relayWs: 'wss://other.test',
    relayToken: 'bob-relay-token-0123456789',
    internalToken: 'bob-internal-token-0123456789',
  );

  /// A device with Alice parked and Bob open.
  Future<AppState> aliceThenBob() async {
    final app = await load();
    await app.saveConfig(alice);
    await app.beginAddAccount();
    await app.saveConfig(bob);
    return app;
  }

  setUp(() {
    dir = Directory.systemTemp.createTempSync('fedi3_accounts_');
    useTempStores(dir);
    ConfigStore.vaultForTesting.clear();
    core = FakeCoreRuntime();
  });

  tearDown(() {
    resetStoreOverrides();
    ConfigStore.vaultForTesting.clear();
    dir.deleteSync(recursive: true);
  });

  test('adding an account leaves the device without an open one', () async {
    final app = await load();
    await app.saveConfig(alice);
    await app.startCore();
    file('saved_notes.json').writeAsStringSync('{"alice":1}');

    await app.beginAddAccount();

    expect(app.config, isNull);
    expect(app.isRunning, isFalse);
    expect(core.stopCalls, 1);
    expect(file('config.json').existsSync(), isFalse);
    expect(file('config.json.bak').existsSync(), isFalse);
    expect(file('saved_notes.json').existsSync(), isFalse);
    expect(app.otherAccounts.single.handle, '@alice@example.test');
    // What is listed about a waiting account holds no credential.
    expect(file('accounts/index.json').readAsStringSync(),
        isNot(contains('token')));
    app.dispose();
  });

  test('each account comes back with its own credentials and data', () async {
    final app = await aliceThenBob();
    file('saved_notes.json').writeAsStringSync('{"bob":1}');
    final aliceId = app.otherAccounts.single.id;
    File('${dir.path}/accounts/$aliceId/saved_notes.json')
        .writeAsStringSync('{"alice":1}');

    await app.switchAccount(aliceId);

    expect(app.config!.username, 'alice');
    expect(app.config!.relayToken, alice.relayToken);
    expect(app.config!.internalToken, alice.internalToken);
    expect(file('saved_notes.json').readAsStringSync(), '{"alice":1}');
    expect(app.otherAccounts.single.handle, '@bob@other.test');

    await app.switchAccount(app.otherAccounts.single.id);

    expect(app.config!.username, 'bob');
    expect(app.config!.relayToken, bob.relayToken);
    expect(file('saved_notes.json').readAsStringSync(), '{"bob":1}');
    // A new start of the app finds the same account open.
    final again = await load();
    expect(again.config!.username, 'bob');
    expect(again.otherAccounts.single.handle, '@alice@example.test');
    app.dispose();
    again.dispose();
  });

  test('the core never runs with the files of another account', () async {
    final app = await aliceThenBob();
    await app.startCore();
    expect(startedAs(), 'bob');

    final switching = app.switchAccount(app.otherAccounts.single.id);
    // What the interface or the watchdog ask meanwhile is refused.
    await app.startCore();
    expect(startedAs(), 'bob');
    await expectLater(app.saveConfig(bob), throwsStateError);
    await switching;

    expect(app.isRunning, isFalse);
    await app.startCore();
    expect(startedAs(), 'alice');
    app.dispose();
  });

  test('hashtags, lists and news of an account are not shown to the next one',
      () async {
    final app = await aliceThenBob();
    final client = FakeHttpClient();
    client.json('GET', '/_fedi3/feeds', {
      'tags': ['bob'],
      'lists': [
        {'id': '1', 'title': 'Friends'}
      ],
    });
    client.json('GET', '/_fedi3/news', {
      'feeds': [
        {'url': 'https://bob.test/rss', 'title': 'Bob'}
      ],
      'saved': 3,
    });
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final api = CoreApi(config: bob);
    await FollowedFeeds.instance.load(api);
    await NewsStore.instance.load(api);
    expect(FollowedFeeds.instance.isEmpty, isFalse);
    expect(NewsStore.instance.isEmpty, isFalse);

    await app.switchAccount(app.otherAccounts.single.id);

    expect(FollowedFeeds.instance.isEmpty, isTrue);
    expect(NewsStore.instance.isEmpty, isTrue);
    expect(NewsStore.instance.saved, 0);
    app.dispose();
  });

  test('read cursors follow the account, the look stays with the device',
      () async {
    final app = await load();
    await app.saveConfig(alice);
    await app.savePrefs(app.prefs.copyWith(
      themeMode: UiThemeMode.dark,
      lastChatSeenMs: 111,
      pinnedChatThreads: ['alice-thread'],
      relayAdminToken: 'alice-admin',
    ));

    await app.beginAddAccount();
    expect(app.prefs.themeMode, UiThemeMode.dark);
    expect(app.prefs.lastChatSeenMs, 0);
    expect(app.prefs.pinnedChatThreads, isEmpty);
    expect(app.prefs.relayAdminToken, isEmpty);

    await app.saveConfig(bob);
    await app.savePrefs(app.prefs.copyWith(lastChatSeenMs: 222));
    await app.switchAccount(app.otherAccounts.single.id);

    expect(app.prefs.themeMode, UiThemeMode.dark);
    expect(app.prefs.lastChatSeenMs, 111);
    expect(app.prefs.pinnedChatThreads, ['alice-thread']);
    expect(app.prefs.relayAdminToken, 'alice-admin');
    expect(file(AccountStore.accountPrefsName).existsSync(), isFalse);
    app.dispose();
  });

  test('removing the open account opens the one used before', () async {
    final app = await aliceThenBob();
    final before = app.accountEpoch;

    await app.removeAccount();

    expect(app.config!.username, 'alice');
    expect(app.otherAccounts, isEmpty);
    expect(app.accountEpoch, greaterThan(before));
    expect(Directory('${dir.path}/accounts').listSync().whereType<Directory>(),
        isEmpty);

    await app.removeAccount();
    expect(app.config, isNull);
    expect(file('config.json').existsSync(), isFalse);
    app.dispose();
  });

  test('signing in again to a waiting account replaces its copy', () async {
    final app = await load();
    await app.saveConfig(alice);
    await app.beginAddAccount();
    final parkedRef = (jsonDecode(
        File('${dir.path}/accounts/${app.otherAccounts.single.id}/config.json')
            .readAsStringSync()) as Map)['_secretRef'] as String;

    await app.saveConfig(alice);

    expect(app.otherAccounts, isEmpty);
    expect(ConfigStore.vaultForTesting, isNot(contains(parkedRef)));
    app.dispose();
  });

  test('a switch interrupted while parking is finished at the next start',
      () async {
    final app = await aliceThenBob();
    final aliceId = app.otherAccounts.single.id;
    app.dispose();
    // The app died after moving only Bob's configuration.
    final bobSummary = AccountSummary.of(bob);
    Directory('${dir.path}/accounts/${bobSummary.id}').createSync();
    file('config.json')
        .renameSync('${dir.path}/accounts/${bobSummary.id}/config.json');
    file('accounts/switch.json').writeAsStringSync(jsonEncode({
      'phase': 'park',
      'park': bobSummary.toJson(),
      'prefs': {'lastChatSeenMs': 5},
      'open': aliceId,
    }));

    final next = await load();

    expect(next.config!.username, 'alice');
    expect(next.config!.relayToken, alice.relayToken);
    expect(next.otherAccounts.single.handle, '@bob@other.test');
    expect(file('accounts/switch.json').existsSync(), isFalse);
    await next.switchAccount(next.otherAccounts.single.id);
    expect(next.config!.relayToken, bob.relayToken);
    expect(next.prefs.lastChatSeenMs, 5);
    next.dispose();
  });

  test('a switch interrupted while opening does not park the new account',
      () async {
    final app = await aliceThenBob();
    final aliceId = app.otherAccounts.single.id;
    await app.beginAddAccount();
    app.dispose();
    // Alice's configuration arrived, the rest of her files did not yet.
    final slot = '${dir.path}/accounts/$aliceId';
    File('$slot/saved_notes.json').writeAsStringSync('{"alice":1}');
    File('$slot/config.json').renameSync(file('config.json').path);
    file('accounts/switch.json')
        .writeAsStringSync(jsonEncode({'phase': 'open', 'open': aliceId}));

    final next = await load();

    expect(next.config!.username, 'alice');
    expect(file('saved_notes.json').readAsStringSync(), '{"alice":1}');
    expect(next.otherAccounts.single.handle, '@bob@other.test');
    next.dispose();
  });

  test('an account id is never a path', () {
    for (final id in ['../outside', 'a/b', r'a\b', '..', 'short', '']) {
      expect(
          AccountSummary.fromJson(
              {'id': id, 'username': 'eve', 'domain': 'evil.test'}),
          isNull,
          reason: id);
    }
    expect(AccountSummary.fromJson(AccountSummary.of(alice).toJson())!.handle,
        '@alice@example.test');
  });

  test('a call in progress keeps the account open', () async {
    final app = await aliceThenBob();
    app.holdCore();
    await expectLater(
        app.switchAccount(app.otherAccounts.single.id), throwsStateError);
    expect(app.config!.username, 'bob');
    app.dispose();
  });
}

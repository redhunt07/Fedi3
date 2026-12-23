import 'dart:async';

import 'package:fedi3/core/core_api.dart';
import 'package:fedi3/services/app_activity.dart';
import 'package:fedi3/services/user_activity.dart';
import 'package:fedi3/state/peer_presence_store.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_http.dart';
import '../support/test_config.dart';

void main() {
  test(
      'equal usernames across domains never share presence and stale devices cannot overwrite an online device',
      () async {
    final client = FakeHttpClient();
    client.json('GET', '/_fedi3/relay/peers', {
      'items': [
        {
          'username': 'panormus',
          'actor_url': 'https://fedi.example/users/panormus',
          'online': true
        },
        {
          'username': 'panormus',
          'actor_url': 'https://fedi.example/users/panormus',
          'online': false
        },
      ]
    });
    client.json('POST', '/_fedi3/presence', {});
    client.json('GET', '/_fedi3/presence', {});
    final store = PeerPresenceStore.forTesting(
        (config) => CoreApi(config: config, client: client));
    addTearDown(store.stop);
    final updated = Completer<void>();
    store.statusByActor.addListener(() {
      if (!updated.isCompleted) updated.complete();
    });
    store.start(buildTestConfig());
    await updated.future.timeout(const Duration(seconds: 2));
    expect(store.statusFor('https://fedi.example/users/panormus'),
        PresenceStatus.online);
    expect(store.statusFor('https://sharkey.example/users/panormus'),
        PresenceStatus.offline);
    expect(store.statusFor('panormus'), PresenceStatus.offline);
  });

  test('P2P presence survives an unavailable relay directory', () async {
    final client = FakeHttpClient();
    client.json('GET', '/_fedi3/relay/peers', {}, statusCode: 503);
    client.json('POST', '/_fedi3/presence', {});
    client.json('GET', '/_fedi3/presence', {
      'items': [
        {
          'actor_id': 'https://peer.example/users/Bob',
          'status': 'busy',
          'updated_at_ms': DateTime.now().millisecondsSinceEpoch,
        },
      ],
    });
    final store = PeerPresenceStore.forTesting(
      (config) => CoreApi(config: config, client: client),
    );
    addTearDown(store.stop);
    final updated = Completer<void>();
    store.statusByActor.addListener(() {
      if (!updated.isCompleted) updated.complete();
    });
    store.start(buildTestConfig());
    await updated.future.timeout(const Duration(seconds: 2));
    expect(
        store.statusFor('https://peer.example/users/Bob'), PresenceStatus.busy);
  });

  test('relay presence survives an unavailable local presence endpoint',
      () async {
    final client = FakeHttpClient();
    client.json('GET', '/_fedi3/relay/peers', {
      'items': [
        {
          'username': 'Bob',
          'actor_url': 'https://relay.example/users/Bob',
          'online': true
        }
      ],
    });
    client.json('POST', '/_fedi3/presence', {});
    client.json('GET', '/_fedi3/presence', {}, statusCode: 503);
    final store = PeerPresenceStore.forTesting(
      (config) => CoreApi(config: config, client: client),
    );
    addTearDown(store.stop);
    final updated = Completer<void>();
    store.statusByActor.addListener(() {
      if (!updated.isCompleted) updated.complete();
    });
    store.start(buildTestConfig());
    await updated.future.timeout(const Duration(seconds: 2));
    expect(store.statusFor('https://relay.example/users/Bob'),
        PresenceStatus.online);
  });

  test('calls, lives, stories and reels publish busy and restore the choice',
      () async {
    final client = FakeHttpClient();
    client.json('GET', '/_fedi3/relay/peers', {});
    client.json('POST', '/_fedi3/presence', {});
    client.json('GET', '/_fedi3/presence', {});
    final store = PeerPresenceStore.forTesting(
        (config) => CoreApi(config: config, client: client));
    addTearDown(store.stop);
    store.start(buildTestConfig());

    List<String> published() => [
          for (var i = 0; i < client.requests.length; i++)
            if (client.requests[i].method == 'POST' &&
                client.requests[i].url.path == '/_fedi3/presence')
              client.requestBodies[i],
        ];

    await store.setAutoBusy(true);
    expect(store.selfStatus.value, PresenceStatus.busy);
    expect(store.chosenStatus, PresenceStatus.online);
    expect(published().last, contains('busy'));

    await store.setAutoBusy(false);
    expect(store.selfStatus.value, PresenceStatus.online);
    expect(published().last, contains('online'));

    // An explicit away or offline choice is never overridden.
    await store.setSelfStatus(PresenceStatus.offline);
    await store.setAutoBusy(true);
    expect(store.selfStatus.value, PresenceStatus.offline);
    expect(published().last, contains('offline'));
  });

  test('background and inactivity show away, explicit choices stay', () async {
    debugDefaultTargetPlatformOverride = TargetPlatform.linux;
    addTearDown(() {
      debugDefaultTargetPlatformOverride = null;
      AppActivity.update(AppLifecycleState.resumed);
      UserActivity.reset();
    });
    final client = FakeHttpClient();
    client.json('GET', '/_fedi3/relay/peers', {});
    client.json('POST', '/_fedi3/presence', {});
    client.json('GET', '/_fedi3/presence', {});
    final store = PeerPresenceStore.forTesting(
        (config) => CoreApi(config: config, client: client));
    addTearDown(store.stop);
    store.start(buildTestConfig());
    Future<String> lastPublished() async {
      await pumpEventQueue();
      return client.requestBodies.lastWhere((body) => body.contains('status'));
    }

    expect(await lastPublished(), contains('online'));
    AppActivity.update(AppLifecycleState.hidden);
    expect(store.selfStatus.value, PresenceStatus.afk);
    expect(await lastPublished(), contains('afk'));
    // A call goes on in the background.
    await store.setAutoBusy(true);
    expect(await lastPublished(), contains('busy'));
    await store.setAutoBusy(false);
    AppActivity.update(AppLifecycleState.resumed);
    expect(await lastPublished(), contains('online'));

    UserActivity.check(UserActivity.idleAfter);
    expect(await lastPublished(), contains('afk'));
    UserActivity.touch();
    expect(await lastPublished(), contains('online'));
    expect(store.backgroundStatus(), 'away');

    await store.setSelfStatus(PresenceStatus.offline);
    UserActivity.check(UserActivity.idleAfter);
    AppActivity.update(AppLifecycleState.hidden);
    expect(await lastPublished(), contains('offline'));
    expect(store.backgroundStatus(), isNull);
  });

  test('closing the app waits until the contacts know it', () async {
    final client = FakeHttpClient();
    client.json('GET', '/_fedi3/relay/peers', {});
    client.json('POST', '/_fedi3/presence', {});
    client.json('GET', '/_fedi3/presence', {});
    final store = PeerPresenceStore.forTesting(
        (config) => CoreApi(config: config, client: client));
    addTearDown(store.stop);
    store.start(buildTestConfig());
    await pumpEventQueue();
    await store.leave(PresenceStatus.offline);
    expect(client.requestBodies.last, contains('"status":"offline"'));
    expect(client.requestBodies.last, contains('"wait":true'));
  });
}

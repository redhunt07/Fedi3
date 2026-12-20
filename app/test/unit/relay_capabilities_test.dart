import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/services/relay_capabilities.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_http.dart';
import '../support/test_config.dart';

void main() {
  tearDown(() {
    RelayCapabilities.resetTurnPoolCache();
    CoreHttp.reset();
  });

  test('TURN operators keep distinct credentials for each native ICE URL', () {
    final pool = RelayCapabilities.parseTurnPool([
      {
        'urls': ['turn:a.example:3478?transport=udp', 'turns:a.example:5349'],
        'username': 'a',
        'credential': 'secret-a'
      },
      {
        'urls': ['turn:b.example:3478'],
        'username': 'b',
        'credential': 'secret-b'
      },
    ]);
    expect(pool, hasLength(3));
    expect(pool[0]['credential'], 'secret-a');
    expect(pool[1]['credential'], 'secret-a');
    expect(pool[2]['credential'], 'secret-b');
    expect(pool.every((item) => item['urls'] is String), isTrue);
    expect(
        RelayCapabilities.parseTurnPool([
          {
            'urls': ['https://bad.example']
          }
        ]),
        isEmpty);
  });

  test('provisioning never follows a redirect with relay credentials',
      () async {
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(statusCode: 302));
    CoreHttp.useTestClient(client);
    final cfg = buildTestConfig().copyWith(relayWs: 'wss://relay.example');
    expect(await RelayCapabilities.turnPool(cfg), isEmpty);
    expect(client.requests.single.followRedirects, isFalse);
    expect(client.requests.single.url.host, 'relay.example');
    expect(client.requests.single.headers['Authorization'],
        'Bearer ${cfg.relayToken}');
  });

  test('TURN provisioning retries transient relay failures', () async {
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(statusCode: 503));
    CoreHttp.useTestClient(client);
    final cfg = buildTestConfig().copyWith(relayWs: 'wss://relay.example');
    expect(await RelayCapabilities.turnPool(cfg), isEmpty);
    expect(client.requests, hasLength(3));
  });

  test('TURN provisioning caches a successful pool for the session', () async {
    final client = FakeHttpClient();
    client.json('GET', '/_fedi3/relay/turn/alice', [
      {
        'urls': ['turn:relay.example:3478?transport=udp'],
        'username': 'relay',
        'credential': 'secret',
      }
    ]);
    CoreHttp.useTestClient(client);
    final cfg = buildTestConfig().copyWith(relayWs: 'wss://relay.example');
    final first = await RelayCapabilities.turnPool(cfg);
    final second = await RelayCapabilities.turnPool(cfg);
    expect(first, hasLength(1));
    expect(second, first);
    expect(client.requests, hasLength(1));
  });

  test('TURN cache refreshes credentials close to their expiry', () async {
    final client = FakeHttpClient();
    final expiry =
        DateTime.now().add(const Duration(seconds: 5)).millisecondsSinceEpoch ~/
            1000;
    client.json('GET', '/_fedi3/relay/turn/alice', [
      {
        'urls': ['turn:relay.example:3478'],
        'username': '$expiry:alice',
        'credential': 'short-lived'
      }
    ]);
    CoreHttp.useTestClient(client);
    final cfg = buildTestConfig().copyWith(relayWs: 'wss://relay.example');
    await RelayCapabilities.turnPool(cfg);
    await RelayCapabilities.turnPool(cfg);
    expect(client.requests, hasLength(2));
  });

  test('TURN cache refreshes after account credentials change', () async {
    final client = FakeHttpClient();
    client.json('GET', '/_fedi3/relay/turn/alice', [
      {
        'urls': ['turn:relay.example:3478'],
        'username': 'static',
        'credential': 'secret'
      }
    ]);
    CoreHttp.useTestClient(client);
    final cfg = buildTestConfig().copyWith(relayWs: 'wss://relay.example');
    await RelayCapabilities.turnPool(cfg);
    await RelayCapabilities.turnPool(
        cfg.copyWith(relayToken: 'replacement-token-1234'));
    expect(client.requests, hasLength(2));
  });

  test('push registration sends only provider and opaque device token',
      () async {
    final client = FakeHttpClient(defaultResponse: FakeHttpResponse());
    CoreHttp.useTestClient(client);
    final cfg = buildTestConfig().copyWith(relayWs: 'wss://relay.example');
    await RelayCapabilities.registerPush(cfg, 'apns', 'opaque-test-token');
    final request = client.requests.single;
    expect(request.method, 'PUT');
    expect(jsonDecode((request as dynamic).body as String), {
      'provider': 'apns',
      'token': 'opaque-test-token',
    });
  });
}

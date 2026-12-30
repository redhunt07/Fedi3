import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/services/android_push.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_http.dart';
import '../support/test_config.dart';

/// Stands for PushWake.kt and the push service behind it.
class FakePhone {
  String choice = 'google';
  bool google = true;
  Map<String, String> apps = {};

  /// Null when the push service refuses the registration.
  String? nextAddress = 'https://fcm.googleapis.com/fcm/send/one';
  String? endpoint;
  String? failure;
  String? distributor;
  bool onRelay = false;
  bool proven = false;
  int registrations = 0;

  Future<Object?> call(MethodCall call) async {
    switch (call.method) {
      case 'state':
        return {
          'installation': 'installation-0123456789',
          'choice': choice,
          'google': google,
          'self': 'org.fedi3.client',
          'apps': apps,
          'endpoint': endpoint,
          'pub_key': endpoint == null ? null : 'key',
          'auth': endpoint == null ? null : 'auth',
          'failure': failure,
          'works': onRelay && proven,
        };
      case 'choose':
        choice = call.arguments as String;
      case 'register':
        registrations++;
        final wanted = (call.arguments as Map)['distributor'] as String;
        if (wanted != distributor) {
          await this.call(const MethodCall('unregister'));
        }
        distributor = wanted;
        if (nextAddress == null) {
          failure = 'INTERNAL_ERROR';
          changed();
        } else if (endpoint != nextAddress) {
          endpoint = nextAddress;
          changed();
        }
      case 'onRelay':
        onRelay = call.arguments == endpoint;
      case 'unregister':
        endpoint = null;
        failure = null;
        distributor = null;
        onRelay = proven = false;
    }
    return null;
  }

  void changed() => unawaited(TestDefaultBinaryMessengerBinding
      .instance.defaultBinaryMessenger
      .handlePlatformMessage(
          AndroidPush.channel.name,
          const StandardMethodCodec()
              .encodeMethodCall(const MethodCall('changed')),
          (_) {}));

  void wakeupArrives() {
    proven = true;
    changed();
  }
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const relay = '/_fedi3/relay/push/alice';
  final config = buildTestConfig().copyWith(relayWs: 'wss://relay.example');
  late FakePhone phone;
  late FakeHttpClient client;
  late AndroidPush push;
  late bool wanted;
  late Directory stores;

  setUp(() {
    stores = Directory.systemTemp.createTempSync('fedi3_android_push_');
    useTempStores(stores);
    phone = FakePhone();
    client = FakeHttpClient()
      ..json('GET', '/_fedi3/relay/push-config', {
        'enabled': true,
        'providers': ['unifiedpush'],
        'vapid_public_key': 'vapid',
      })
      ..json('PUT', relay, {'expires_at_ms': 1})
      ..route('DELETE', relay, FakeHttpResponse(statusCode: 204));
    CoreHttp.useTestClient(client);
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(AndroidPush.channel, phone.call);
    wanted = true;
    push = AndroidPush.forTesting(wanted: () async => wanted);
  });
  tearDown(() {
    push.dispose();
    CoreHttp.reset();
    resetStoreOverrides();
    stores.deleteSync(recursive: true);
  });

  Future<void> settle() async {
    for (var i = 0; i < 20; i++) {
      await pumpEventQueue();
    }
  }

  int sent(String method) =>
      client.requests.where((r) => r.method == method).length;

  test('Google works without a choice, once a wakeup has arrived', () async {
    push.start(buildTestAppState(config: config));
    await settle();
    expect(phone.distributor, 'org.fedi3.client');
    final body = jsonDecode(client.lastBody) as Map<String, dynamic>;
    expect(body['provider'], 'unifiedpush');
    expect(body['token'], phone.endpoint);
    expect(body['webpush_keys'], {'pub_key': 'key', 'auth': 'auth'});
    expect(push.source, PushSource.starting, reason: 'nothing arrived yet');

    phone.wakeupArrives();
    await settle();
    expect(push.source, PushSource.push);
    // Coming back to the app does not repeat a fresh registration.
    push.setForeground(true);
    await settle();
    expect(sent('PUT'), 1);
  });

  test('a new address reaches the relay', () async {
    push.start(buildTestAppState(config: config));
    await settle();
    phone.endpoint = phone.nextAddress = 'https://fcm.googleapis.com/new';
    phone.onRelay = false;
    phone.changed();
    await settle();
    expect(jsonDecode(client.lastBody)['token'], phone.endpoint);
    expect(phone.onRelay, isTrue);
  });

  test('an app of UnifiedPush takes the place of Google', () async {
    phone.apps = {'io.heckel.ntfy': 'ntfy'};
    push.start(buildTestAppState(config: config));
    await settle();
    phone.nextAddress = 'https://ntfy.example/up1';
    await push.choose('io.heckel.ntfy');
    await settle();
    expect(phone.distributor, 'io.heckel.ntfy');
    expect(jsonDecode(client.lastBody)['token'], 'https://ntfy.example/up1');
  });

  test('without push the service goes on by itself', () async {
    phone.google = false;
    push.start(buildTestAppState(config: config));
    await settle();
    expect(push.source, PushSource.noGoogle);

    phone.google = true;
    client.json('GET', '/_fedi3/relay/push-config', {
      'enabled': true,
      'providers': ['unifiedpush'],
      'vapid_public_key': null,
    });
    await push.sync();
    expect(push.source, PushSource.noRelay, reason: 'relay up to 1.0.1');
    expect(phone.registrations, 0);
    expect(sent('PUT'), 0);
  });

  testWidgets('a relay slow to look up the address is waited for',
      (tester) async {
    client.handler = (request) async {
      if (request.method == 'PUT') {
        await Future<void>.delayed(const Duration(seconds: 9));
      }
      return client.routes['${request.method} ${request.url.path}']!;
    };
    push.start(buildTestAppState(config: config));
    await tester.pump();
    await tester.pump(const Duration(seconds: 10));
    await tester.pump();
    expect(phone.onRelay, isTrue);
  });

  test('an account without a relay keeps the service', () async {
    push.start(buildTestAppState(
        config: config.copyWith(relayWs: '', relayToken: '')));
    await settle();
    expect(push.source, PushSource.noAccountRelay);
    expect(phone.registrations, 0);
    expect(client.requests, isEmpty);
  });

  test('a refusal is not asked again at once', () async {
    phone.nextAddress = null;
    push.start(buildTestAppState(config: config));
    await settle();
    expect(push.source, PushSource.refused);
    expect(phone.registrations, 1);
    push.setForeground(true);
    await settle();
    expect(phone.registrations, 2);
  });

  test('a relay that does not answer leaves push as it was', () async {
    push.start(buildTestAppState(config: config));
    await settle();
    phone.wakeupArrives();
    await settle();
    client.sendError = const SocketException('offline');
    final reopened = AndroidPush.forTesting();
    addTearDown(reopened.dispose);
    reopened.start(buildTestAppState(config: config));
    await settle();
    expect(reopened.source, PushSource.push);
    expect(phone.onRelay && phone.proven, isTrue);
  });

  test('turning it off revokes the registration', () async {
    push.start(buildTestAppState(config: config));
    await settle();
    await push.choose(AndroidPush.service);
    expect(push.source, PushSource.service);
    expect(phone.endpoint, isNull);
    expect(sent('DELETE'), 1);
    expect(client.lastHeader('X-Fedi3-Push-Installation'),
        'installation-0123456789');

    await push.choose(AndroidPush.google);
    await settle();
    expect(phone.endpoint, isNotNull);
    wanted = false;
    await push.sync();
    expect(phone.endpoint, isNull, reason: 'no notifications wanted at all');
  });
}

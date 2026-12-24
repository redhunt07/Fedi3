import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/chat_models.dart';
import 'package:fedi3/services/app_activity.dart';
import 'package:fedi3/services/incoming_call_notifications.dart';
import 'package:fedi3/ui/widgets/call/incoming_call_prompt.dart';
import 'package:fedi3/ui/shell.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/on_lock.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

void main() {
  testWidgets('a call hides the whole app on a tablet, not on a computer',
      (tester) async {
    await setUpPumpEnv(tester);
    tester.view
      ..physicalSize = const Size(1200, 800)
      ..devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await pumpScreen(
      tester,
      IncomingCallDialog(
        call: IncomingCall(ChatCallSignal(
          id: 1,
          fromActor: 'https://remote.test/users/bob',
          toActor: null,
          callId: 'call',
          action: 'invite',
          data: const {'media': 'audio'},
          createdAtMs: 0,
        )),
        onAnswer: (_) {},
      ),
    );
    final page = find.descendant(
        of: find.byType(Dialog), matching: find.byType(DecoratedBox));
    final whole = tester.getSize(page.first) == const Size(1200, 800);
    expect(whole, defaultTargetPlatform == TargetPlatform.android);
    await tester.pumpWidget(const SizedBox());
  },
      variant: const TargetPlatformVariant(
          {TargetPlatform.android, TargetPlatform.linux}));

  testWidgets('a call in another chat rings while a pushed screen is open',
      (tester) async {
    await setUpPumpEnv(tester);
    var ready = false;
    final now = DateTime.now().millisecondsSinceEpoch;
    final client = FakeHttpClient();
    client.handler = (request) => FakeHttpResponse(
            body: jsonEncode({
          'items': ready && request.url.path == '/_fedi3/chat/call/signals'
              ? [
                  {
                    'id': 99,
                    'thread_id': 'other-chat',
                    'thread_title': 'Other caller',
                    'from_actor': 'https://remote.test/users/bob',
                    'call_id': 'while-settings',
                    'action': 'invite',
                    'data': {'media': 'audio'},
                    'created_at_ms': now,
                  }
                ]
              : []
        }));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, Shell(appState: app));
    await tester.pumpAndSettle();
    Navigator.of(tester.element(find.byType(Shell))).push(
        MaterialPageRoute<void>(
            builder: (_) => const Scaffold(body: Text('Another screen'))));
    await tester.pumpAndSettle();
    ready = true;
    // The shell polls every 3 s. Pump past a couple of cadences so the invite
    // is fetched after [ready] flips, independent of when the previous timer
    // tick happened during the route transition.
    for (var i = 0; i < 12; i++) {
      await tester.pump(const Duration(seconds: 1));
      if (find.byType(IncomingCallDialog).evaluate().isNotEmpty) break;
    }
    expect(find.byType(IncomingCallDialog), findsOneWidget);
    expect(find.text('Other caller'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('global incoming call polling makes one request across chats',
      (tester) async {
    await setUpPumpEnv(tester);
    final now = DateTime.now().millisecondsSinceEpoch;
    final client = FakeHttpClient();
    client.handler = (request) {
      if (request.url.path == '/_fedi3/chat/threads') {
        return FakeHttpResponse(
            body: jsonEncode({
          'items': [
            {'thread_id': 'newer-chat', 'title': 'Newer'},
            {'thread_id': 'incoming-chat', 'title': 'Incoming'},
          ],
        }));
      }
      if (request.url.path == '/_fedi3/chat/call/signals') {
        expect(request.url.queryParameters.containsKey('thread_id'), isFalse);
        final timestamp = now;
        final after = int.parse(request.url.queryParameters['after_ms']!);
        return FakeHttpResponse(
            body: jsonEncode({
          'items': timestamp <= after
              ? []
              : [
                  {
                    'id': 2,
                    'thread_id': 'incoming-chat',
                    'thread_title': 'Incoming',
                    'from_actor': 'https://remote.test/users/bob',
                    'call_id': 'incoming-call',
                    'action': 'invite',
                    'data': {'media': 'video'},
                    'created_at_ms': timestamp,
                  },
                ],
        }));
      }
      return FakeHttpResponse(body: '{"items":[],"next":null}');
    };
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, Shell(appState: app));
    for (var i = 0; i < 8; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    expect(tester.takeException(), isNull);
    expect(find.byType(IncomingCallDialog), findsOneWidget);
    expect(find.text('Incoming'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a call rings once the hidden app is back, not before',
      (tester) async {
    await setUpPumpEnv(tester);
    final onLock = recordOnLock();
    var ready = false;
    final client = FakeHttpClient();
    client.handler = (request) => FakeHttpResponse(
            body: jsonEncode({
          'items': ready && request.url.path == '/_fedi3/chat/call/signals'
              ? [
                  {
                    'id': 7,
                    'thread_id': 'chat',
                    'thread_title': 'Bob',
                    'from_actor': 'https://remote.test/users/bob',
                    'call_id': 'locked',
                    'action': 'invite',
                    'data': {'media': 'audio'},
                    'created_at_ms': DateTime.now().millisecondsSinceEpoch,
                  }
                ]
              : []
        }));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    addTearDown(() => AppActivity.update(AppLifecycleState.resumed));
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, Shell(appState: app));
    await tester.pumpAndSettle();
    Future<void> passes() async {
      for (var i = 0; i < 24; i++) {
        await tester.pump(const Duration(milliseconds: 250));
      }
    }

    AppActivity.update(AppLifecycleState.hidden);
    ready = true;
    await passes();
    expect(find.byType(IncomingCallDialog), findsNothing);
    expect(onLock, isEmpty, reason: 'the service rings');
    await app.stopCore();
    await tester.pump();
    AppActivity.update(AppLifecycleState.resumed);
    await app.startCore();
    await passes();
    expect(find.byType(IncomingCallDialog), findsOneWidget);
    expect(onLock, contains('showOnLock'));
    expect(onLock, isNot(contains('leaveLock')));
    await tester.pumpWidget(const SizedBox());
  });

  for (final action in ['accept', 'decline']) {
    testWidgets('ringing stops when another device sends $action',
        (tester) async {
      await setUpPumpEnv(tester);
      final onLock = recordOnLock();
      final now = DateTime.now().millisecondsSinceEpoch;
      final config = buildTestConfig();
      final self = '${config.publicBaseUrl}/users/${config.username}';
      Map<String, Object> signal(int id, String from, String kind) => {
            'id': id,
            'thread_id': 'chat',
            'thread_title': 'Bob',
            'from_actor': from,
            'call_id': 'answered-$action',
            'action': kind,
            'data': {'media': 'audio'},
            'created_at_ms': now + id,
          };
      final signals = [signal(1, 'https://remote.test/users/bob', 'invite')];
      final sent = <String>[];
      final client = FakeHttpClient();
      client.handler = (request) {
        if (request.url.path == '/_fedi3/chat/call/signal') {
          sent.add(request.url.path);
        }
        if (request.url.path != '/_fedi3/chat/call/signals') {
          return FakeHttpResponse(body: '{"items":[],"next":null}');
        }
        final after = int.parse(request.url.queryParameters['after_id'] ?? '0');
        return FakeHttpResponse(
            body: jsonEncode({
          'items': signals.where((s) => (s['id'] as int) > after).toList(),
        }));
      };
      CoreHttp.useTestClient(client);
      addTearDown(CoreHttp.reset);
      final app = buildTestAppState(config: config, core: FakeCoreRuntime());
      await app.startCore();
      await pumpScreen(tester, Shell(appState: app));
      Future<void> pumpUntil(bool Function() done) async {
        for (var i = 0; i < 40 && !done(); i++) {
          await tester.pump(const Duration(milliseconds: 250));
        }
      }

      bool ringing() => find.byType(IncomingCallDialog).evaluate().isNotEmpty;
      await pumpUntil(ringing);
      expect(ringing(), isTrue);
      // Another member leaving the same call does not stop it.
      signals.add(signal(2, 'https://remote.test/users/carol', 'leave'));
      for (var i = 0; i < 20; i++) {
        await tester.pump(const Duration(milliseconds: 250));
      }
      expect(ringing(), isTrue);
      signals.add(signal(3, self, action));
      await pumpUntil(() => !ringing());
      await tester.pump(const Duration(seconds: 1));
      expect(ringing(), isFalse);
      expect(sent, isEmpty, reason: 'the call is not declined again');
      expect(onLock.toSet(), {'showOnLock', 'leaveLock'});
      expect(onLock.last, 'leaveLock');
      await tester.pumpWidget(const SizedBox());
    });
  }
}

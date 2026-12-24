/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/services/call/call_session.dart';
import 'package:fedi3/services/incoming_call_notifications.dart';
import 'package:fedi3/model/chat_models.dart';
import 'package:fedi3/ui/screens/call_screen.dart';
import 'package:fedi3/ui/widgets/call/call_bar.dart';
import 'package:fedi3/ui/widgets/call/call_labels.dart';
import 'package:fedi3/ui/widgets/call/corner_tile.dart';
import 'package:fedi3/ui/widgets/call/incoming_call_prompt.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_call.dart';
import '../support/on_lock.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

const carol = 'https://remote.test/users/carol';

/// Lets the call go on for [seconds].
Future<void> passes(WidgetTester tester, num seconds) async {
  for (var i = 0; i < seconds * 5; i++) {
    await tester.pump(const Duration(milliseconds: 200));
  }
}

/// An app with the call bar and a button that opens a call.
Future<FakeCall> pumpCaller(WidgetTester tester,
    {String media = 'audio', bool group = false, bool incoming = false}) async {
  await setUpPumpEnv(tester);
  final fake = FakeCall();
  final state = buildTestAppState(config: buildTestConfig());
  if (incoming) fake.callId = 'theirs';
  final navigator = GlobalKey<NavigatorState>();
  await pumpScreen(
    tester,
    CallBarHost(
      navigator: navigator,
      child: Navigator(
        key: navigator,
        onGenerateRoute: (_) => MaterialPageRoute<void>(
          builder: (context) => Scaffold(
            body: TextButton(
              onPressed: () => navigator.currentState!.push(
                MaterialPageRoute<void>(
                  builder: (_) => CallScreen(
                    appState: state,
                    threadId: 'thread',
                    title: group ? 'Friends' : 'Bob',
                    mediaType: media,
                    isGroup: group,
                    incoming: incoming,
                    callId: incoming ? 'theirs' : null,
                    remoteActor: incoming ? FakeCall.bob : null,
                  ),
                ),
              ),
              child: const Text('Start'),
            ),
          ),
        ),
      ),
    ),
  );
  await tester.tap(find.text('Start'));
  await passes(tester, 1);
  addTearDown(() => CallSession.current.value = null);
  return fake;
}

/// Ends whatever is still running, so that no timer survives the test.
Future<void> end(WidgetTester tester) async {
  await tester.runAsync(() async {});
  final session = CallSession.current.value;
  if (session != null) await tester.runAsync(session.hangUp);
  await passes(tester, 3);
  await tester.pumpWidget(const SizedBox());
  await passes(tester, 1);
}

void main() {
  test('the duration shows the hours', () {
    expect(callClock(const Duration(seconds: 65)), '01:05');
    expect(
        callClock(const Duration(hours: 1, minutes: 2, seconds: 3)), '1:02:03');
  });

  testWidgets('a refused call says so and closes', (tester) async {
    final fake = await pumpCaller(tester);
    expect(find.text('Ringing…'), findsWidgets);
    fake.receive('decline');
    await passes(tester, 2.4);
    expect(find.text('Call declined'), findsWidgets);
    await passes(tester, 2);
    expect(find.text('Start'), findsOneWidget);
    expect(CallSession.current.value, isNull);
    expect(fake.actions, isNot(contains('leave')));
    await end(tester);
  });

  testWidgets('a busy person is told apart from one that refuses',
      (tester) async {
    final fake = await pumpCaller(tester);
    fake.receive('decline', data: {'reason': 'busy'});
    await passes(tester, 2.4);
    expect(find.text('On another call'), findsWidgets);
    await end(tester);
  });

  testWidgets('the invitation is repeated and ends without an answer',
      (tester) async {
    final fake = await pumpCaller(tester);
    await passes(tester, 20);
    expect(fake.actions.where((a) => a == 'invite').length, greaterThan(2));
    await passes(tester, 41);
    expect(CallSession.current.value, isNull);
    expect(fake.actions.last, 'leave');
    await end(tester);
  });

  testWidgets('a call without a microphone tells what to check',
      (tester) async {
    await setUpPumpEnv(tester);
    final fake = FakeCall()..microphone = false;
    await pumpScreen(
        tester,
        CallScreen(
          appState: buildTestAppState(config: buildTestConfig()),
          threadId: 'thread',
          title: 'Bob',
          mediaType: 'audio',
        ));
    await passes(tester, 1);
    expect(find.text('The call could not start'), findsWidgets);
    expect(fake.actions, isEmpty);
    await end(tester);
  });

  testWidgets('going back keeps the call, and the bar returns to it',
      (tester) async {
    final fake = await pumpCaller(tester);
    await tester.tap(find.byType(BackButton));
    await passes(tester, 1);
    expect(find.text('Start'), findsOneWidget);
    expect(CallSession.current.value, isNotNull);
    expect(fake.actions, isNot(contains('leave')));
    await tester.tap(find.text('Bob'));
    await passes(tester, 1);
    expect(find.text('End call'), findsOneWidget);
    expect(CallSession.current.value, isNotNull);

    await tester.tap(find.text('End call'));
    await passes(tester, 1);
    expect(find.text('Start'), findsOneWidget);
    expect(fake.actions.last, 'leave');
    await end(tester);
  });

  testWidgets('an answer repeats the accept until the offer comes',
      (tester) async {
    final fake = await pumpCaller(tester, incoming: true);
    await passes(tester, 4);
    expect(fake.actions.where((a) => a == 'accept').length, 2);
    fake.receive('offer', data: {'sdp': 'theirs', 'type': 'offer'});
    await passes(tester, 4);
    expect(fake.actions.where((a) => a == 'answer').length, 1);
    final accepts = fake.actions.where((a) => a == 'accept').length;
    // The offer comes again: the answer was lost, so it is repeated as it is.
    fake.receive('offer', data: {'sdp': 'theirs', 'type': 'offer', 'try': 2});
    await passes(tester, 10);
    expect(fake.actions.where((a) => a == 'answer').length, 2);
    expect(fake.native.where((m) => m == 'createAnswer').length, 1);
    expect(fake.actions.where((a) => a == 'accept').length, accepts);
    await end(tester);
  });

  testWidgets('a signal that is confirmed late does not hold the call up',
      (tester) async {
    final fake = await pumpCaller(tester);
    fake
      ..confirmsAfter = const Duration(seconds: 10)
      ..receive('accept');
    await passes(tester, 4);
    expect(fake.actions, contains('offer'));
    fake.receive('answer', data: {'sdp': 'theirs', 'type': 'answer'});
    await passes(tester, 2.4);
    expect(fake.native, contains('setRemoteDescription'));
    fake.confirmsAfter = Duration.zero;
    await passes(tester, 10);
    await end(tester);
  });

  testWidgets('the caller that gives up while it is answered ends the call',
      (tester) async {
    await setUpPumpEnv(tester);
    final fake = await pumpCaller(tester, incoming: true);
    fake.receive('leave');
    await passes(tester, 4.5);
    expect(CallSession.current.value, isNull);
    expect(fake.actions, isNot(contains('leave')));
    await end(tester);
  });

  testWidgets('one member that refuses does not end a group call',
      (tester) async {
    final fake = await pumpCaller(tester, group: true);
    fake
      ..receive('decline')
      ..receive('accept', from: carol);
    await passes(tester, 6);
    expect(CallSession.current.value, isNotNull);
    expect(fake.sent.where((s) => s.action == 'offer').map((s) => s.to),
        everyElement(carol));
    expect(fake.actions, contains('offer'));
    // The others may not have seen the invitation yet.
    final invites = fake.actions.where((a) => a == 'invite').length;
    await passes(tester, 6);
    expect(
        fake.actions.where((a) => a == 'invite').length, greaterThan(invites));
    await end(tester);
  });

  testWidgets('the camera can be added to an audio call', (tester) async {
    final fake = await pumpCaller(tester);
    fake.receive('accept');
    await passes(tester, 4);
    await tester.tap(find.byIcon(Icons.videocam_off_rounded));
    await passes(tester, 1);
    expect(CallSession.current.value!.media.cameraOn, isTrue);
    expect(find.byIcon(Icons.videocam_rounded), findsOneWidget);
    expect(fake.sent.where((s) => s.action == 'state').last.data['camera'],
        isTrue);
    await end(tester);
  });

  testWidgets('a muted person is shown as muted', (tester) async {
    final fake = await pumpCaller(tester);
    fake
      ..receive('accept')
      ..receive('state', data: {'mic': false, 'camera': false});
    await passes(tester, 4);
    expect(find.byIcon(Icons.mic_off_rounded), findsOneWidget);
    await end(tester);
  });

  testWidgets('the buttons leave a video alone until the next tap',
      (tester) async {
    final fake = await pumpCaller(tester);
    fake.receive('accept');
    await passes(tester, 4);
    final session = CallSession.current.value!;
    session.phase = CallPhase.connected;
    session.participants.single.renderer = RTCVideoRenderer()
      ..value = const RTCVideoValue(
          width: 640, height: 480, rotation: 0, renderVideo: true);
    fake.receive('state', data: {'mic': true, 'camera': true});
    await passes(tester, 3);
    expect(find.text('End call').hitTestable(), findsOneWidget);
    await passes(tester, 6);
    expect(find.text('End call').hitTestable(), findsNothing);
    await tester.tapAt(const Offset(400, 300));
    await passes(tester, 1);
    expect(find.text('End call').hitTestable(), findsOneWidget);
    await end(tester);
  });

  testWidgets('the own picture goes to the corner it is dragged to',
      (tester) async {
    await setUpPumpEnv(tester);
    await pumpScreen(
        tester,
        const CornerTile(
          margin: EdgeInsets.all(10),
          child: SizedBox(width: 100, height: 100, key: Key('own')),
        ));
    final own = find.byKey(const Key('own'));
    final area = tester.getRect(find.byType(CornerTile));
    expect(tester.getBottomRight(own), area.bottomRight - const Offset(10, 10));
    await tester.drag(own, Offset(-area.width * 0.7, -area.height * 0.7));
    await tester.pumpAndSettle();
    expect(tester.getTopLeft(own), area.topLeft + const Offset(10, 10));
  });

  group('two calls at the same time', () {
    ChatCallSignal invite(String from) => ChatCallSignal(
          id: 1,
          threadId: 'thread',
          fromActor: from,
          toActor: null,
          callId: 'theirs',
          action: 'invite',
          data: const {},
          createdAtMs: 0,
        );

    testWidgets('people who call each other get one call', (tester) async {
      final fake = await pumpCaller(tester);
      final session = CallSession.current.value!;
      expect(session.crosses(invite('https://z.test/users/z')), isFalse);
      expect(session.crosses(invite('https://a.test/users/a')), isTrue);
      await session.answerInstead(invite('https://a.test/users/a'));
      await passes(tester, 1);
      expect(fake.actions.last, 'accept');
      expect(fake.callId, 'theirs');
      expect(session.ended, isFalse);
      await end(tester);
    });

    testWidgets('above the lock screen there is only the call', (tester) async {
      await setUpPumpEnv(tester);
      final onLock = recordOnLock();
      final fake = FakeCall();
      await pumpScreen(tester, const Scaffold());
      final page = tester.element(find.byType(Scaffold));
      final listener = IncomingCallListener(
          appState: buildTestAppState(config: buildTestConfig()),
          context: () => page)
        ..start();
      addTearDown(() => CallSession.current.value = null);
      fake.receive('invite', call: fake.callId = 'theirs');
      listener.poll();
      await passes(tester, 1);
      expect(onLock.toSet(), {'showOnLock'});
      await tester.tap(find.byIcon(Icons.call_rounded));
      await tester.pump();
      expect(onLock.last, 'hideOnLock', reason: 'the app is below');
      await passes(tester, 1);
      expect(onLock.last, 'showOnLock');
      expect(find.byType(CallScreen), findsOneWidget);
      // Reduced to a bar, the call leaves the chats in view.
      await tester.binding.handlePopRoute();
      await tester.pump();
      expect(onLock.last, 'leaveLock');
      listener.stop();
      await end(tester);
    });

    testWidgets('a third person gets a busy answer', (tester) async {
      final fake = await pumpCaller(tester);
      final mine = fake.callId;
      final listener = IncomingCallListener(
          appState: buildTestAppState(config: buildTestConfig()),
          context: () => tester.element(find.byType(Scaffold).first))
        ..start();
      fake.receive('invite',
          from: carol, call: 'other', thread: 'other-thread');
      listener.poll();
      await passes(tester, 1);
      expect(find.byType(IncomingCallDialog), findsNothing);
      final busy = fake.sent.last;
      expect((busy.action, busy.to, busy.data['reason']),
          ('decline', carol, 'busy'));
      expect(CallSession.current.value!.callId, mine);
      listener.stop();
      await end(tester);
    });
  });

  test('what an incoming call shows', () {
    final call = IncomingCall(ChatCallSignal(
      id: 1,
      threadKind: 'group',
      fromActor: carol,
      toActor: null,
      callId: 'c',
      action: 'conference_start',
      data: const {'media': 'video'},
      createdAtMs: 0,
    ));
    expect((call.title, call.isVideo, call.isGroup, call.isConference),
        ('carol', true, true, true));
  });
}

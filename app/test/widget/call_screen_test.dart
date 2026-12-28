import 'dart:convert';
import 'dart:async';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/ui/screens/call_screen.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/foundation.dart'
    show TargetPlatform, debugDefaultTargetPlatformOverride;
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';

import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

void main() {
  testWidgets(
      'closing while microphone capture starts releases late native resources',
      (tester) async {
    await setUpPumpEnv(tester);
    final messenger =
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    final captured = Completer<Map<String, dynamic>>();
    final methods = <String>[];
    for (final name in ['FlutterWebRTC.Event', 'FlutterWebRTC/Texture1']) {
      messenger.setMockMethodCallHandler(
          MethodChannel(name), (_) async => null);
    }
    messenger.setMockMethodCallHandler(
        const MethodChannel('FlutterWebRTC.Method'), (call) async {
      methods.add(call.method);
      if (call.method == 'createVideoRenderer') return {'textureId': 1};
      if (call.method == 'getUserMedia') return captured.future;
      return null;
    });
    addTearDown(() => messenger.setMockMethodCallHandler(
        const MethodChannel('FlutterWebRTC.Method'), null));
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{"items":[]}'));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    await pumpScreen(
        tester,
        CallScreen(
            appState: buildTestAppState(config: buildTestConfig()),
            threadId: 't1',
            title: 'Call',
            mediaType: 'audio'));
    await tester.pump();
    expect(methods, contains('getUserMedia'));
    await tester.pumpWidget(const SizedBox());
    captured.complete({
      'streamId': 'late-stream',
      'audioTracks': [
        {
          'id': 'late-mic',
          'label': 'Microphone',
          'kind': 'audio',
          'enabled': true
        }
      ],
      'videoTracks': []
    });
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(methods, contains('trackDispose'));
    expect(methods, contains('streamDispose'));
    expect(client.requestsFor('POST', '/_fedi3/chat/call/signal'), isEmpty);
  });
  testWidgets(
      'accepted direct call creates offer and keeps early ICE until answer',
      (tester) async {
    await setUpPumpEnv(tester);
    final messenger =
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    final nativeCalls = <String>[];
    for (final channel in [
      'FlutterWebRTC.Event',
      'FlutterWebRTC/Texture1',
      'FlutterWebRTC/peerConnectionEventpc-test',
    ]) {
      messenger.setMockMethodCallHandler(
          MethodChannel(channel), (_) async => null);
    }
    messenger.setMockMethodCallHandler(
        const MethodChannel('FlutterWebRTC.Method'), (call) async {
      nativeCalls.add(call.method);
      switch (call.method) {
        case 'createVideoRenderer':
          return {'textureId': 1};
        case 'getUserMedia':
          return {
            'streamId': 'local-test',
            'audioTracks': [],
            'videoTracks': []
          };
        case 'createPeerConnection':
          return {'peerConnectionId': 'pc-test'};
        case 'createOffer':
          return {'sdp': 'test-offer', 'type': 'offer'};
        case 'getRemoteDescription':
          return {'sdp': 'test-answer', 'type': 'answer'};
        default:
          return null;
      }
    });
    final client = FakeHttpClient();
    String? callId;
    final sentActions = <String>[];
    int? firstSignalMs;
    client.handler = (request) {
      if (request.url.path == '/_fedi3/chat/call/signal') {
        final body = jsonDecode(client.lastBody) as Map<String, dynamic>;
        callId = body['call_id'] as String;
        sentActions.add(body['action'] as String);
        return FakeHttpResponse(body: '{"ok":true,"sent":1,"queued":0}');
      }
      if (request.url.path == '/_fedi3/chat/call/signals' && callId != null) {
        final after = int.parse(request.url.queryParameters['after_ms']!);
        final afterId =
            int.tryParse(request.url.queryParameters['after_id'] ?? '') ?? 0;
        firstSignalMs ??= after + 1;
        final now = firstSignalMs!;
        final rows = [
          {
            'id': 1,
            'action': 'ice',
            'data': {
              'candidate': 'early-candidate',
              'sdp_mid': '0',
              'sdp_mline_index': 0
            },
            'created_at_ms': now
          },
          {'id': 2, 'action': 'accept', 'data': {}, 'created_at_ms': now + 1},
          if (sentActions.contains('offer'))
            {
              'id': 3,
              'action': 'answer',
              'data': {'sdp': 'test-answer', 'type': 'answer'},
              'created_at_ms': now + 2
            },
        ]
            .where((s) => (s['id'] as int) > afterId)
            .map((s) => {
                  ...s,
                  'call_id': callId,
                  'from_actor': 'https://remote.test/users/bob',
                })
            .toList();
        return FakeHttpResponse(body: jsonEncode({'items': rows}));
      }
      return FakeHttpResponse(body: '{"items":[]}');
    };
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    await pumpScreen(
        tester,
        CallScreen(
          appState: buildTestAppState(config: buildTestConfig()),
          threadId: 'thread-test',
          title: 'Bob',
          mediaType: 'audio',
        ));
    // The caller waits briefly for ICE gathering so the offer carries
    // candidates; the fake clock must advance past that window.
    for (var i = 0; i < 40; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    expect(tester.takeException(), isNull);
    expect(sentActions.where((s) => s == 'offer'), hasLength(1),
        reason:
            'native=$nativeCalls; sent=$sentActions; requests=${client.requests.map((r) => r.url.path).toList()}; texts=${tester.widgetList<Text>(find.byType(Text)).map((w) => w.data).toList()}');
    expect(nativeCalls, contains('createPeerConnection'));
    expect(nativeCalls, contains('addCandidate'));
    expect(nativeCalls.indexOf('setRemoteDescription'),
        lessThan(nativeCalls.indexOf('addCandidate')));
    // Receiving an SDP answer alone must not claim a connected media session.
    expect(find.text('Connecting…'), findsWidgets);
    await tester.pumpWidget(const SizedBox());
    await tester.pump();
  });

  testWidgets(
      'Android video call exposes screen sharing and arms the projection service',
      (tester) async {
    await setUpPumpEnv(tester);
    debugDefaultTargetPlatformOverride = TargetPlatform.android;
    addTearDown(() => debugDefaultTargetPlatformOverride = null);
    final messenger =
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    final nativeCalls = <String>[];
    final keepAliveCalls = <String>[];
    final displayCapture = Completer<Map<String, dynamic>>();
    for (final name in ['FlutterWebRTC.Event', 'FlutterWebRTC/Texture1']) {
      messenger.setMockMethodCallHandler(
          MethodChannel(name), (_) async => null);
    }
    messenger.setMockMethodCallHandler(
        const MethodChannel('org.fedi3.client/keepalive'), (call) async {
      keepAliveCalls.add(call.method);
      return true;
    });
    messenger.setMockMethodCallHandler(
        const MethodChannel('FlutterWebRTC.Method'), (call) async {
      nativeCalls.add(call.method);
      switch (call.method) {
        case 'createVideoRenderer':
          return {'textureId': 1};
        case 'getUserMedia':
          return {
            'streamId': 'local-test',
            'audioTracks': [
              {'id': 'mic', 'label': 'Mic', 'kind': 'audio', 'enabled': true}
            ],
            'videoTracks': [
              {'id': 'cam', 'label': 'Cam', 'kind': 'video', 'enabled': true}
            ]
          };
        case 'getDisplayMedia':
          return displayCapture.future;
        case 'mediaStreamTrackSwitchCamera':
          // Android returns the new facing direction: false is a successful
          // switch to the rear camera, not a failure.
          return false;
        default:
          return null;
      }
    });
    addTearDown(() {
      for (final channel in [
        'FlutterWebRTC.Method',
        'org.fedi3.client/keepalive',
      ]) {
        messenger.setMockMethodCallHandler(MethodChannel(channel), null);
      }
    });
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{"items":[]}'));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    await pumpScreen(
        tester,
        CallScreen(
          appState: buildTestAppState(config: buildTestConfig()),
          threadId: 'thread-screen',
          title: 'Bob',
          mediaType: 'video',
        ));
    await tester.pump();
    final shareButton = find.byIcon(Icons.screen_share_rounded);
    expect(shareButton, findsOneWidget);

    await tester.tap(find.byIcon(Icons.cameraswitch_rounded));
    await tester.pump();
    expect(nativeCalls, contains('mediaStreamTrackSwitchCamera'));
    expect(find.text('Could not switch the camera.'), findsNothing);
    final localPreview = tester.widget<RTCVideoView>(find.byType(RTCVideoView));
    expect(localPreview.mirror, isFalse);
    expect(tester.takeException(), isNull);

    await tester.tap(shareButton);
    for (var i = 0; i < 10; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }
    expect(keepAliveCalls, contains('startScreenShare'));
    expect(nativeCalls, contains('getDisplayMedia'));
    // A second tap while the OS consent dialog is pending must not create a
    // second native capture session.
    await tester.tap(shareButton);
    await tester.pump();
    expect(nativeCalls.where((m) => m == 'getDisplayMedia'), hasLength(1));
    displayCapture.complete({
      'streamId': 'screen-test',
      'audioTracks': [],
      'videoTracks': [
        {'id': 'screen', 'label': 'Screen', 'kind': 'video', 'enabled': true}
      ]
    });
    for (var i = 0; i < 10; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }
    expect(tester.takeException(), isNull);

    await tester.pumpWidget(const SizedBox());
    for (var i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }
    expect(keepAliveCalls, contains('stopScreenShare'));
  });

  testWidgets('signal polling is a slow safety net, not a 400 ms heartbeat',
      (tester) async {
    await setUpPumpEnv(tester);
    final messenger =
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    for (final name in ['FlutterWebRTC.Event', 'FlutterWebRTC/Texture1']) {
      messenger.setMockMethodCallHandler(
          MethodChannel(name), (_) async => null);
    }
    messenger.setMockMethodCallHandler(
        const MethodChannel('FlutterWebRTC.Method'), (call) async {
      switch (call.method) {
        case 'createVideoRenderer':
          return {'textureId': 1};
        case 'getUserMedia':
          return {
            'streamId': 'local-test',
            'audioTracks': [
              {'id': 'mic', 'label': 'Mic', 'kind': 'audio', 'enabled': true}
            ],
            'videoTracks': []
          };
        default:
          return null;
      }
    });
    addTearDown(() => messenger.setMockMethodCallHandler(
        const MethodChannel('FlutterWebRTC.Method'), null));
    final client =
        FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{"items":[]}'));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);

    await pumpScreen(
        tester,
        CallScreen(
          appState: buildTestAppState(config: buildTestConfig()),
          threadId: 'thread-poll',
          title: 'Bob',
          mediaType: 'audio',
        ));
    await tester.pump();
    final initial =
        client.requestsFor('GET', '/_fedi3/chat/call/signals').length;
    // 1.5 s of ringing: the old 400 ms timer produced three extra fetches.
    for (var i = 0; i < 15; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    final extra =
        client.requestsFor('GET', '/_fedi3/chat/call/signals').length - initial;
    expect(extra, lessThanOrEqualTo(1));
    await tester.pumpWidget(const SizedBox());
    await tester.pump();
  });
}

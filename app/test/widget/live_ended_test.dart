/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/ui/screens/live_screen.dart';
import 'package:fedi3/ui/widgets/live/live_ended_panel.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

void main() {
  testWidgets('viewers are told that the live ended and can close it',
      (tester) async {
    await setUpPumpEnv(tester);
    final messenger =
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    const webrtc = MethodChannel('FlutterWebRTC.Method');
    messenger.setMockMethodCallHandler(webrtc,
        (call) async => {'textureId': 1, 'peerConnectionId': 'pc', 'id': 1});
    addTearDown(() => messenger.setMockMethodCallHandler(webrtc, null));
    const host = 'https://other.test/users/bob';
    Map<String, Object?> poll(String? ended) => {
          'active': ended == null,
          'role': 'viewer',
          'live_id': 'live-1',
          'host_actor': host,
          'viewers': 1,
          'ended': ended,
          'cursor': 0,
        };
    final client = FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'))
      ..json('POST', '/_fedi3/live/poll', poll(null))
      ..json('GET', '/users/bob', {
        'type': 'Person',
        'id': host,
        'preferredUsername': 'bob',
        'name': 'Bob Rossi',
      });
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app =
        buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(
      tester,
      Builder(
        builder: (context) => TextButton(
          onPressed: () => Navigator.of(context).push(MaterialPageRoute<void>(
            builder: (_) =>
                LiveScreen(appState: app, hostActor: host, liveId: 'live-1'),
          )),
          child: const Text('open'),
        ),
      ),
    );
    await tester.tap(find.text('open'));
    for (var i = 0; i < 10; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    expect(find.byType(LiveScreen), findsOneWidget);
    expect(find.byType(LiveEndedPanel), findsNothing);

    client.json('POST', '/_fedi3/live/poll', poll('ended'));
    for (var i = 0; i < 15; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    expect(find.text('Live ended'), findsOneWidget);
    expect(find.text("Bob Rossi's live has ended."), findsOneWidget);
    // Nothing of the live is left behind the message.
    expect(find.byType(TextField), findsNothing);

    await tester.tap(find.text('Close'));
    await tester.pumpAndSettle();
    expect(find.byType(LiveScreen), findsNothing);
    expect(find.text('open'), findsOneWidget);
  });
}

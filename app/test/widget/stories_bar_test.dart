/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/ui/screens/story_viewer_screen.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

void main() {
  testWidgets('shows the live and the call of the other device',
      (tester) async {
    await setUpPumpEnv(tester);
    final config = buildTestConfig();
    final self = '${config.publicBaseUrl}/users/${config.username}';
    var busy = true;
    final client = FakeHttpClient();
    client.handler = (request) => FakeHttpResponse(
            body: jsonEncode(switch (request.url.path) {
          '/_fedi3/timeline/lives' when busy => {
              'items': [
                {
                  'type': 'Create',
                  'actor': self,
                  'object': {
                    'type': 'Note',
                    'attributedTo': self,
                    'fedi3MediaKind': 'live',
                    'fedi3LiveId': 'urn:fedi3:live:x',
                    'fedi3LiveHere': false,
                  },
                }
              ]
            },
          '/_fedi3/devices/activity' => {
              'local': [],
              'remote': [
                if (busy)
                  {
                    'device': 'phone',
                    'activity': {
                      'kind': 'call',
                      'id': 'c',
                      'title': 'Bob',
                      'active': true
                    },
                  },
              ],
            },
          _ => {'items': []},
        }));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final app = buildTestAppState(config: config, core: FakeCoreRuntime());
    await app.startCore();
    await pumpScreen(tester, Scaffold(body: StoriesBar(appState: app)));
    for (var i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    expect(find.text('Your live'), findsOneWidget);
    expect(find.text('On a call on another device: Bob'), findsOneWidget);

    busy = false;
    await tester.pump(const Duration(seconds: 21));
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.text('Your live'), findsNothing);
    expect(find.textContaining('On a call'), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });
}

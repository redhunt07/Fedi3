/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/services/instance_repository.dart';
import 'package:fedi3/ui/widgets/instance_badge.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/fake_http.dart';
import '../support/pump_app.dart';

double _contrast(Color a, Color b) {
  final x = a.computeLuminance() + 0.05;
  final y = b.computeLuminance() + 0.05;
  return x > y ? x / y : y / x;
}

void main() {
  late FakeHttpClient client;

  Future<void> pumpBadge(WidgetTester tester, String url,
      {bool isFedi3 = false, double width = 220, double textScale = 1}) async {
    await setUpPumpEnv(tester);
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    // The answer comes from real file access, outside the fake clock.
    await tester.runAsync(() => InstanceRepository.instance.lookup(url));
    await pumpScreen(
      tester,
      Center(
        child: SizedBox(
          width: width,
          child: Row(children: [
            Flexible(child: InstanceBadge(actorUrl: url, isFedi3: isFedi3)),
          ]),
        ),
      ),
      textScale: textScale,
    );
    await tester.pump();
  }

  setUp(() {
    client = FakeHttpClient()
      ..handler = (request) {
        final host = request.url.host;
        if (host == 'offline.test') return FakeHttpResponse(statusCode: 502);
        final body = request.url.path == '/.well-known/nodeinfo'
            ? {
                'links': [
                  {
                    'rel': 'http://nodeinfo.diaspora.software/ns/schema/2.0',
                    'href': 'https://$host/nodeinfo/2.0',
                  }
                ]
              }
            : {
                'software': {'name': host.split('.').first, 'version': '1.2'},
                'metadata': {
                  'nodeName': host == 'mastodon.test'
                      ? 'Mastodon'
                      : 'A very long instance name that cannot fit',
                },
              };
        return FakeHttpResponse(body: jsonEncode(body));
      };
  });

  testWidgets('shows platform and instance name in the platform color',
      (tester) async {
    await pumpBadge(tester, 'https://misskey.test/users/a', textScale: 2);
    expect(find.text('Misskey'), findsOneWidget);
    expect(
        find.text('A very long instance name that cannot fit'), findsOneWidget);
    expect(
        find.byWidgetPredicate((w) =>
            w is Container && w.color == PlatformStyle.of('misskey').color),
        findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('a generic instance name gives way to the host', (tester) async {
    await pumpBadge(tester, 'https://mastodon.test/users/a');
    expect(find.text('Mastodon'), findsOneWidget);
    expect(find.text('mastodon.test'), findsOneWidget);
  });

  testWidgets('an unreachable server has a badge only when it is Fedi3',
      (tester) async {
    await pumpBadge(tester, 'https://offline.test/users/a');
    expect(find.byType(Text), findsNothing);
    await pumpBadge(tester, 'https://offline.test/users/b', isFedi3: true);
    expect(find.text('Fedi3'), findsOneWidget);
    expect(find.text('offline.test'), findsOneWidget);
  });

  test('every platform color keeps its label readable', () {
    final styles = [...PlatformStyle.known.values, PlatformStyle.of('other')];
    for (final style in styles) {
      expect(_contrast(style.color, style.onColor), greaterThanOrEqualTo(4.5),
          reason: style.label);
    }
    expect(PlatformStyle.of('other').label, 'Other');
  });
}

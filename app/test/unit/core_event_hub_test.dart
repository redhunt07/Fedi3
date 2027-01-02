/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/services/core_event_stream.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_http.dart';
import '../support/test_config.dart';

void main() {
  tearDown(CoreHttp.reset);

  test('listeners share one SSE connection and keep their kind filter',
      () async {
    final client = FakeHttpClient();
    client.route(
      'GET',
      '/_fedi3/stream',
      FakeHttpResponse(
        headers: const {'content-type': 'text/event-stream'},
        body: 'data: {"kind":"chat","ts_ms":1}\n\n'
            'data: {"kind":"notification","ts_ms":2}\n\n',
      ),
    );
    CoreHttp.useTestClient(client);
    final cfg = buildTestConfig();
    final all = CoreEventStream(config: cfg).stream().toList();
    final chat = CoreEventStream(config: cfg).stream(kind: 'chat').toList();
    final allEvents = await all;
    final chatEvents = await chat;
    expect(allEvents.map((e) => e.kind), ['chat', 'notification']);
    expect(chatEvents.map((e) => e.kind), ['chat']);
    expect(client.requestsFor('GET', '/_fedi3/stream'), hasLength(1));

    // Whoever shows a state learns that it may have missed something.
    var opened = 0;
    final kinds = await CoreEventStream(config: cfg)
        .stream(onOpen: () => opened++)
        .map((e) => e.kind)
        .toList();
    expect(opened, 1);
    expect(kinds, ['chat', 'notification']);

    // Once the shared connection ended, a new listener opens a fresh one.
    await CoreEventStream(config: cfg).stream().toList();
    expect(client.requestsFor('GET', '/_fedi3/stream'), hasLength(3));
  });
}

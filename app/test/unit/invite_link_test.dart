/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/invite_link.dart';
import 'package:fedi3/services/relay_capabilities.dart';
import 'package:fedi3/services/starter_pack_service.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_http.dart';
import '../support/test_config.dart';

void main() {
  tearDown(CoreHttp.reset);

  test('both forms of an invitation give the same account', () {
    final web = InviteLink.tryParse('https://relay.example/invite/alice')!;
    final app = InviteLink.tryParse(
        'fedi3://invite?relay=https%3A%2F%2Frelay.example&user=Alice')!;
    expect(app, web);
    expect(web.handle, '@alice@relay.example');
    expect(web.actorUrl, 'https://relay.example/users/alice');
    expect(web.relay.ws, 'wss://relay.example');
    expect(InviteLink.tryParse('Join me: https://relay.example/invite/alice'),
        web);
    expect(
        InviteLink.tryParse('https://relay.example:8443/invite/alice')!.webUrl,
        'https://relay.example:8443/invite/alice');
  });

  test('anything else is refused', () {
    for (final raw in [
      '',
      '/',
      'hello',
      'http://relay.example/invite/alice',
      'https://relay.example/users/alice',
      'https://relay.example/invite/',
      'https://relay.example/invite/a%22b',
      'https://user:pw@relay.example',
      'fedi3://pair?relay=https://relay.example&code=x',
      'fedi3://invite?relay=http://relay.example&user=alice',
      'fedi3://invite?relay=https://a@relay.example&user=alice',
      'fedi3://invite?relay=https://relay.example/x&user=alice',
      'fedi3://invite?user=alice',
      'fedi3://invite?relay=%ZZ&user=alice',
    ]) {
      expect(InviteLink.tryParse(raw), isNull, reason: raw);
    }
  });

  test('an account without a public relay has no invitation', () {
    expect(
        InviteLink.forConfig(
            buildTestConfig(publicBaseUrl: 'http://127.0.0.1:8787')),
        isNull);
    expect(InviteLink.forConfig(buildTestConfig())!.webUrl,
        'https://example.test/invite/alice');
  });

  test('bundled starter packs are readable and bad accounts are dropped', () {
    final packs = StarterPackService.parse(
        File('assets/starter_packs.json').readAsStringSync());
    expect(packs, isNotEmpty);
    expect(packs.first.title('it'), 'Scoprire il fediverso');
    expect(packs.first.title('fr'), packs.first.title('en'));

    final parsed = StarterPackService.parse(
        '{"schema":"fedi3-starter-packs/v1","packs":['
        '{"id":"a","title":{"en":"A"},"accounts":["ok@host.example","bad","x@y/z"]},'
        '{"id":"b","title":{"en":"B"},"accounts":["bad"]}]}');
    expect(parsed.single.accounts, ['ok@host.example']);
    expect(
        () => StarterPackService.parse('{"packs":[]}'), throwsFormatException);
  });

  test('relay people leave out the account itself', () async {
    final client = FakeHttpClient();
    client.json('GET', '/_fedi3/relay/peers', {
      'items': [
        {'username': 'alice', 'actor_url': 'https://example.test/users/alice'},
        {'username': 'bob', 'actor_url': 'https://example.test/users/bob'},
        {'username': 'bob', 'actor_url': 'https://example.test/users/bob'},
        {'username': 'eve'},
      ]
    });
    CoreHttp.useTestClient(client);
    expect(await StarterPackService.relayPeople(buildTestConfig()),
        ['bob@example.test']);
  });

  test('registration refusals come from clear answers only', () async {
    Future<RegistrationRefusal?> ask(FakeHttpClient client) {
      CoreHttp.useTestClient(client);
      return RelayCapabilities.registrationRefusal(
          'https://relay.example', 'alice');
    }

    expect(await ask(FakeHttpClient()), isNull);
    expect(await ask(FakeHttpClient(sendError: StateError('offline'))), isNull);
    expect(
        await ask(FakeHttpClient()
          ..json('GET', '/nodeinfo/2.0', {'openRegistrations': false})),
        RegistrationRefusal.closed);
    expect(
        await ask(FakeHttpClient()
          ..json('GET', '/nodeinfo/2.0', {'openRegistrations': true})
          ..json('GET', '/.well-known/webfinger',
              {'subject': 'acct:alice@relay.example'})),
        RegistrationRefusal.usernameTaken);
  });
}

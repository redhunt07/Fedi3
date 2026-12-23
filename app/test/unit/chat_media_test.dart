/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:typed_data';

import 'package:fedi3/core/core_api.dart';
import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/chat_models.dart';
import 'package:fedi3/model/contact_key.dart';
import 'package:fedi3/services/media_upload_service.dart';
import 'package:fedi3/ui/utils/chat_media_url.dart';
import 'package:flutter_test/flutter_test.dart';

import '../support/fake_http.dart';
import '../support/test_config.dart';

const _number = '123450678912345067891234506789123450678912345067891234506789';

ContactKey _contact() => const ContactKey(
      actor: 'https://fedi3.test/users/bob',
      fingerprint: 'fp',
      safetyNumber: _number,
    );

void main() {
  tearDown(CoreHttp.reset);

  test('the local address carries the signature the core expects', () {
    // The same values are in `chat_media.rs`.
    const src = 'https://relay.example/users/bob/media/0123.bin';
    final url = encryptedMediaUrl(
      buildTestConfig(internalToken: 'token'),
      const ChatAttachment(
          id: '1', url: src, mediaType: 'image/png', name: 'a b.png'),
      mediaType: 'image/png',
    );
    final uri = Uri.parse(url);
    expect(uri.host, '127.0.0.1');
    expect(uri.pathSegments, ['_fedi3', 'chat', 'media', 'a b.png']);
    expect(uri.queryParameters['src'], src);
    expect(uri.queryParameters['sig'],
        'f8e45b0a713e52c57df91a4f22df86a98337bc40ecd5a97d5d7439636fb1f31f');
    expect(url, isNot(contains('token')));
  });

  test('encrypted and local addresses are recognized', () {
    const reference =
        'https://relay.example/users/bob/media/0.bin#fedi3-e2e=1.k';
    expect(isEncryptedMediaReference(reference), isTrue);
    expect(isEncryptedMediaReference('https://relay.example/a.png'), isFalse);
    final local = encryptedMediaUrl(
      buildTestConfig(),
      const ChatAttachment(id: '1', url: reference, mediaType: 'image/png'),
      mediaType: 'image/png',
    );
    expect(isPrivateMediaUrl(local), isTrue);
    expect(isPrivateMediaUrl('https://relay.example/a.png'), isFalse);
    // The key travels as a query value, never as a fragment that is dropped.
    expect(Uri.parse(local).queryParameters['src'], reference);
  });

  test('chat files are uploaded only through the encrypting route', () async {
    final client = FakeHttpClient();
    client.json('POST', '/_fedi3/chat/media', {
      'id': 'x',
      'url': 'https://relay.example/users/alice/media/x.bin#fedi3-e2e=1.k',
      'mediaType': 'image/png',
      'width': 4,
      'height': 3,
      'blurhash': 'hash',
    });
    CoreHttp.useTestClient(client);
    final attachment = await MediaUploadService.uploadChat(
      CoreApi(config: buildTestConfig()),
      bytes: Uint8List.fromList([1, 2, 3]),
      filename: 'foto.png',
    );
    expect(client.requests, hasLength(1));
    expect(client.lastRequest.url.path, '/_fedi3/chat/media');
    expect(attachment, {
      'id': 'x',
      'url': 'https://relay.example/users/alice/media/x.bin#fedi3-e2e=1.k',
      'mediaType': 'image/png',
      'name': 'foto.png',
      'width': 4,
      'height': 3,
      'blurhash': 'hash',
    });
  });

  test('a forwarded file keeps its key and its preview', () {
    final json = {
      'id': '1',
      'url': 'https://relay.example/v.bin#fedi3-e2e=1.k',
      'mediaType': 'video/mp4',
      'name': 'v.mp4',
      'thumb': 'https://relay.example/t.bin#fedi3-e2e=1.t',
    };
    expect(ChatAttachment.fromJson(json).toJson(), json);
  });

  group('safety code', () {
    test('matches the code of the contact', () {
      final code = SafetyCode.encode(
          number: _number, selfActor: 'https://fedi3.test/users/bob');
      expect(SafetyCode.check(code, _contact()), SafetyCodeResult.match);
    });

    test('tells a wrong key from a wrong person', () {
      final other = '9' * 60;
      expect(
        SafetyCode.check(
            SafetyCode.encode(
                number: other, selfActor: 'https://fedi3.test/users/bob/'),
            _contact()),
        SafetyCodeResult.mismatch,
      );
      expect(
        SafetyCode.check(
            SafetyCode.encode(
                number: other, selfActor: 'https://fedi3.test/users/carol'),
            _contact()),
        SafetyCodeResult.otherContact,
      );
    });

    test('refuses other codes and never matches an empty number', () {
      expect(SafetyCode.check('https://example.test', _contact()),
          SafetyCodeResult.unknown);
      const empty = ContactKey(
          actor: 'https://fedi3.test/users/bob',
          fingerprint: '',
          safetyNumber: '');
      final code = SafetyCode.encode(
          number: '', selfActor: 'https://fedi3.test/users/bob');
      expect(SafetyCode.check(code, empty), isNot(SafetyCodeResult.match));
    });

    test('is read in twelve groups of five digits', () {
      expect(_contact().groups, hasLength(12));
      expect(_contact().groups.join(), _number);
    });
  });
}

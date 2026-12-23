/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter_test/flutter_test.dart';
import 'package:fedi3/services/call_media_policy.dart';
import 'package:fedi3/ui/utils/media_url.dart';

void main() {
  group('thumbUrl', () {
    test('requests the derived preview for Fedi3 media URLs', () {
      expect(
        thumbUrl('https://relay.example/users/alice/media/abc.webp'),
        'https://relay.example/users/alice/media/abc.webp?thumb=1',
      );
    });

    test('keeps existing query parameters', () {
      expect(
        thumbUrl('https://relay.example/users/alice/media/abc.webp?v=2'),
        'https://relay.example/users/alice/media/abc.webp?v=2&thumb=1',
      );
    });

    test('leaves non-http URLs untouched', () {
      expect(thumbUrl('file:///tmp/a.png'), 'file:///tmp/a.png');
      expect(thumbUrl(''), '');
      const signed = 'https://files.example/a.webp?X-Signature=ab&a=1&a=2';
      expect(thumbUrl(signed), signed);
      expect(videoPosterUrl('https://files.example/a.mp4'), isNull);
      expect(videoPosterUrl('https://relay.example/users/bob/media/a.mp4'),
          'https://relay.example/users/bob/media/a.mp4?thumb=1');
    });
  });

  group('CallMediaPolicy', () {
    test('captures mono 48 kHz audio with echo cancellation', () {
      final constraints = CallMediaPolicy.audioConstraints(desktop: false);
      expect(constraints['channelCount'], 1);
      expect(constraints['sampleRate'], 48000);
      expect(constraints['echoCancellation'], true);
      expect(constraints['noiseSuppression'], true);
      expect(constraints.containsKey('optional'), false);
    });

    test('adds the selected desktop input device', () {
      final constraints = CallMediaPolicy.audioConstraints(
        desktop: true,
        inputDeviceId: 'alsa_input.usb-mic',
      );
      final optional = constraints['optional'] as List<dynamic>;
      expect(optional.first, {'sourceId': 'alsa_input.usb-mic'});
    });

    test('prefers Opus with in-band FEC', () {
      final prefs = CallMediaPolicy.audioCodecPreferences();
      expect(prefs.first.mimeType, 'audio/opus');
      expect(prefs.first.clockRate, 48000);
      expect(prefs.first.sdpFmtpLine, contains('useinbandfec=1'));
    });

    test('keeps 1:1 video above group calls', () {
      expect(
        CallMediaPolicy.videoBitrateOneToOne,
        greaterThan(CallMediaPolicy.videoBitrateGroup),
      );
      expect(
        CallMediaPolicy.screenShareBitrate,
        greaterThan(CallMediaPolicy.videoBitrateOneToOne),
      );
    });
  });
}

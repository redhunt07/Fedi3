/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/services/video_poster_service.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('the hidden poster player decodes without hardware acceleration', () {
    // A hardware decoder needs a surface the hidden player does not have:
    // MediaCodec crashed the app while saving a live replay.
    expect(posterVideoConfiguration.enableHardwareAcceleration, isFalse);
  });
}

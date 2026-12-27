/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/utils/plain_letters.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('accents and capitals do not count', () {
    expect(plainLetters('Connettività È più'), 'connettivita e piu');
  });
}

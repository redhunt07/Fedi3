/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

@TestOn('linux')
library;

import 'dart:ffi';

import 'package:fedi3/services/libmpv.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('the libmpv of the package is found by its path', () {
    expect(
        libmpvIn([
          '7f10-7f20 r-xp 00000000 08:01 12   /usr/lib/libmpvextra.so.1',
          '7f20-7f30 rw-p 00000000 00:00 0 ',
          '7f30-7f40 r--p 00000000 00:2f 77   '
              '/tmp/.mount_Fedi3 test/usr/lib/libmpv.so.1',
        ]),
        '/tmp/.mount_Fedi3 test/usr/lib/libmpv.so.1');
    expect(libmpvIn(['7f20-7f30 rw-p 00000000 00:00 0 ']), isNull);
  });

  test('opening the loaded libmpv does not load another', () {
    DynamicLibrary.open('libmpv.so');
    final path = loadedLibmpv();
    expect(path, isNotNull);
    DynamicLibrary.open(path!);
    expect(loadedLibmpv(), path);
  });
}
